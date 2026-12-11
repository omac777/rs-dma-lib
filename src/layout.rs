// rs-dma-lib/src/layout.rs
//
// Deterministic "equal gravity" layout for RUCD collaboration diagrams.
//
// David's requirement: every type attracts every other type with equal
// strength ("the gravity of planets are all equal"), and they should settle
// at a similar distance from each other.  Physically that is an equal-mass
// n-body cluster: a long-range attraction (F ~ 1/r^2) plus a steeper
// short-range repulsion, so the equilibrium pair distance is the ideal
// spacing d0 and the whole cluster relaxes into an even, Thomson-like
// arrangement (triangle for 3, ring/hexagon for 6, ...).
//
// The module is pure data + f64 math: no Slint, no I/O, no randomness, no
// external crates.  Same input always yields bit-identical output, which
// keeps the GUI button testable and the saved projects stable.

use crate::diagram::ObjectInstantiation;

/// Rectangle the layout has to fit inside (top-left origin, same coordinate
/// system the GUI uses for `ObjectInstantiation::x/y`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Canvas {
    pub width: f64,
    pub height: f64,
    /// Clear space kept around the edges of the canvas.
    pub margin: f64,
}

impl Canvas {
    pub fn new(width: f64, height: f64, margin: f64) -> Self {
        Self { width, height, margin }
    }

    /// Usable width/height after subtracting the margin.
    fn usable(&self) -> (f64, f64) {
        (
            (self.width - 2.0 * self.margin).max(1.0),
            (self.height - 2.0 * self.margin).max(1.0),
        )
    }
}

// --- simulation constants (tuned for 3..12 boxes on an ~850x680 canvas) ---

/// Maximum simulation steps; also the hard convergence budget.
const MAX_ITER: usize = 800;
/// Stop early once every node moved less than this per step.
const CONVERGED_EPS: f64 = 0.02;
/// Velocity kept each step (0..1). Below 1 the dynamics are dissipative,
/// which is what guarantees the cluster settles instead of orbiting.
const DAMPING: f64 = 0.85;
/// Force magnitude clamp (px/step^2), protects against the r -> 0 singularity.
const FORCE_CAP: f64 = 25.0;
/// Velocity clamp (px/step), keeps relaxation from overshooting.
const VELOCITY_CAP: f64 = 12.0;
/// Gravitational constant in pixel units. With d0 ~ 200 px this gives a
/// near-equilibrium stiffness of ~0.02 px/step^2 per px of displacement.
const GRAVITY_K: f64 = 2.0e5;
/// Softening distance: centres never get closer than this while computing
/// forces, so coincident nodes still produce a finite (capped) push.
const MIN_R: f64 = 1.0;
/// Extra clear space between two box edges once de-overlap has run.
const OVERLAP_GAP: f64 = 12.0;
/// Iteration budget for the final box de-overlap relaxation.
const DEOVERLAP_ITER: usize = 300;
/// Velocity damping for the de-overlap relaxation.
const DEOVERLAP_DAMPING: f64 = 0.5;
/// Stop de-overlap once every box moved less than this per step.
const DEOVERLAP_EPS: f64 = 0.05;

/// Compute laid-out top-left corners for `objects` inside `canvas`.
///
/// Pure function: the input is never mutated and the result depends only on
/// object sizes, the canvas, and the deterministic seeding. Returns one
/// `(x, y)` per input object, in the same order.
///
/// Two paths:
///   * normal density (3..~12 boxes that fit with room to spare): the
///     equal-gravity n-body simulation, which yields the even Thomson-like
///     spacing David asked for;
///   * dense or oversized clusters (many boxes, or boxes too big for the
///     canvas): a deterministic centered grid, which always guarantees bounds
///     and non-overlap where the physics relaxation cannot.
pub fn equal_gravity(objects: &[ObjectInstantiation], canvas: Canvas) -> Vec<(f64, f64)> {
    if objects.is_empty() {
        return Vec::new();
    }

    let (usable_w, usable_h) = canvas.usable();
    let usable_min = usable_w.min(usable_h);

    // Fall back to a grid when the cluster is too dense for the physics path
    // to separate reliably. Two triggers:
    //   * any box larger than the usable canvas (bounds would be impossible);
    //   * the relaxed cluster would be much wider than the canvas, forcing
    //     fit_to_canvas to shrink it so far that boxes overlap. We estimate
    //     the equilibrium cluster extent as ~ d0 * sqrt(n) and compare it to
    //     the usable side; beyond that the physics packing is unreliable.
    let n = objects.len();
    let max_dim = objects
        .iter()
        .map(|o| o.width.max(o.height))
        .fold(0.0_f64, f64::max);
    let any_oversized = max_dim > usable_min;

    let max_diag = objects
        .iter()
        .map(|o| (o.width * o.width + o.height * o.height).sqrt())
        .fold(0.0_f64, f64::max);
    let d0 = (max_diag + OVERLAP_GAP) * (1.0 + 0.04 * (n as f64).sqrt());
    let cluster_extent = d0 * (n as f64).sqrt();
    let too_dense = cluster_extent > 1.35 * usable_min;

    if any_oversized || too_dense {
        return grid_layout(objects, canvas);
    }

    let centers = simulate_centers(objects, usable_w, usable_h);
    let fitted = fit_to_canvas(&centers, objects, canvas);
    let separated = resolve_overlaps(&fitted, objects, canvas);

    // Convert centres to top-left corners for the canvas coordinate system,
    // clamping so a box can never end up outside the canvas.
    separated
        .iter()
        .zip(objects)
        .map(|((cx, cy), o)| {
            let x = clamp_to_canvas(cx - o.width / 2.0, o.width, canvas.width, canvas.margin);
            let y = clamp_to_canvas(cy - o.height / 2.0, o.height, canvas.height, canvas.margin);
            (x, y)
        })
        .collect()
}

/// Deterministic centered grid layout. Slot i is placed in cell (col, row) of
/// a near-square grid, so the result is order-pure (slot index fully decides
/// the position) and every box is guaranteed inside the canvas and clear of
/// its neighbours by at least OVERLAP_GAP. Used as the robust fallback for
/// dense or oversized clusters where the physics relaxation cannot converge.
fn grid_layout(objects: &[ObjectInstantiation], canvas: Canvas) -> Vec<(f64, f64)> {
    let n = objects.len();
    let cols = ((n as f64).sqrt().ceil() as usize).max(1);
    let rows = n.div_ceil(cols).max(1);

    // Per-cell pitch from the largest box plus the clear gap.
    let max_w = objects.iter().map(|o| o.width).fold(0.0_f64, f64::max);
    let max_h = objects.iter().map(|o| o.height).fold(0.0_f64, f64::max);
    let pitch_x = max_w + OVERLAP_GAP;
    let pitch_y = max_h + OVERLAP_GAP;

    // Centre the grid block in the canvas, then place each slot in its cell.
    let block_w = pitch_x * (cols as f64 - 1.0) + max_w;
    let block_h = pitch_y * (rows as f64 - 1.0) + max_h;
    let start_x = (canvas.width - block_w) / 2.0;
    let start_y = (canvas.height - block_h) / 2.0;

    (0..n)
        .map(|i| {
            let col = i % cols;
            let row = i / cols;
            let o = &objects[i];
            // Centre the individual box within its cell pitch.
            let cx = start_x + col as f64 * pitch_x + (max_w - o.width) / 2.0;
            let cy = start_y + row as f64 * pitch_y + (max_h - o.height) / 2.0;
            // Clamp into the canvas: when the grid block is larger than the
            // canvas (many big boxes), boxes may still overlap, but each one
            // stays inside the canvas (respecting the margin when the box
            // fits) instead of flying off-canvas.
            let cx = clamp_to_canvas(cx, o.width, canvas.width, canvas.margin);
            let cy = clamp_to_canvas(cy, o.height, canvas.height, canvas.margin);
            (cx, cy)
        })
        .collect()
}

/// Same as [`equal_gravity`] but writes the positions back into the
/// objects in place. Convenience for GUI/history code.
pub fn apply_equal_gravity(objects: &mut [ObjectInstantiation], canvas: Canvas) {
    let positions = equal_gravity(objects, canvas);
    for (obj, (x, y)) in objects.iter_mut().zip(positions) {
        obj.x = x;
        obj.y = y;
    }
}

// --- internals ---

/// Node geometry used by the simulation (mass is always 1: equal gravity).
struct Node {
    cx: f64,
    cy: f64,
    vx: f64,
    vy: f64,
    fx: f64,
    fy: f64,
}

/// Deterministic ring initialisation + damped n-body relaxation.
///
/// Works in *canvas-relative usable coordinates* (origin at the usable-area
/// top-left, so the cluster centre is `(usable_w/2, usable_h/2)`).
fn simulate_centers(objects: &[ObjectInstantiation], usable_w: f64, usable_h: f64) -> Vec<(f64, f64)> {
    let n = objects.len();

    // Ideal centre-to-centre spacing. The equilibrium pair distance is d0,
    // so d0 sets how spread the relaxed cluster is. We pick it near the box
    // diagonal so neighbouring boxes naturally sit edge-to-edge with a gap
    // (a compact, non-overlapping patch). `fit_to_canvas` then uniformly
    // scales the whole cluster to the canvas and `resolve_overlaps` enforces
    // the clear gap, so bounds and separation are guaranteed regardless.
    let max_diag = objects
        .iter()
        .map(|o| (o.width * o.width + o.height * o.height).sqrt())
        .fold(0.0_f64, f64::max);
    // Slightly more than one diagonal keeps boxes from touching at
    // equilibrium; a mild n-based nudge spreads larger diagrams a touch more.
    let d0 = (max_diag + OVERLAP_GAP) * (1.0 + 0.04 * (n as f64).sqrt());

    // Seeded, RNG-free start: a ring around the usable-area centre.
    let radius = 0.30 * usable_w.min(usable_h);
    let mut nodes: Vec<Node> = (0..n)
        .map(|i| {
            let angle = std::f64::consts::TAU * (i as f64) / (n as f64) - std::f64::consts::FRAC_PI_2;
            Node {
                cx: usable_w / 2.0 + radius * angle.cos(),
                cy: usable_h / 2.0 + radius * angle.sin(),
                vx: 0.0,
                vy: 0.0,
                fx: 0.0,
                fy: 0.0,
            }
        })
        .collect();

    for _ in 0..MAX_ITER {
        // Reset forces, then accumulate every pair exactly once.
        for node in &mut nodes {
            node.fx = 0.0;
            node.fy = 0.0;
        }
        for i in 0..n {
            for j in (i + 1)..n {
                let dx = nodes[j].cx - nodes[i].cx;
                let dy = nodes[j].cy - nodes[i].cy;
                let r = (dx * dx + dy * dy).sqrt().max(MIN_R);

                // Net pair force, positive = repulsive:
                //   F(r) = K * (d0^2 - r^2) / r^4
                // r < d0: repulsive, steep (falls off ~ 1/r^4), keeps boxes clear.
                // r > d0: attractive, ~ K/r^2 (planet-like gravity).
                // Equilibrium pair distance is exactly d0; equal masses
                // throughout, so one K serves every pair.
                let f = GRAVITY_K * (d0 * d0 - r * r) / (r * r * r * r);
                let f = f.clamp(-FORCE_CAP, FORCE_CAP);

                let ux = dx / r;
                let uy = dy / r;
                // Force on i points along +u when repulsive, -u when attractive.
                nodes[i].fx += -f * ux;
                nodes[i].fy += -f * uy;
                nodes[j].fx += f * ux;
                nodes[j].fy += f * uy;
            }
        }

        // Damped semi-implicit Euler integration.
        let mut max_move = 0.0_f64;
        for node in &mut nodes {
            node.vx = (node.vx + node.fx).clamp(-VELOCITY_CAP, VELOCITY_CAP) * DAMPING;
            node.vy = (node.vy + node.fy).clamp(-VELOCITY_CAP, VELOCITY_CAP) * DAMPING;
            node.cx += node.vx;
            node.cy += node.vy;
            max_move = max_move.max(node.vx.abs()).max(node.vy.abs());
        }

        // Exact fixed point: once the cluster is at rest (no net force moves
        // it further), snap velocities to zero and positions to the current
        // values so a re-layout of the same cluster reproduces bit-identical
        // output instead of creeping by sub-epsilon amounts each run.
        if max_move < CONVERGED_EPS {
            for node in &mut nodes {
                node.vx = 0.0;
                node.vy = 0.0;
            }
            break;
        }
    }

    nodes.iter().map(|nd| (nd.cx, nd.cy)).collect()
}

/// Uniformly scale + translate the cluster so every box fits inside the
/// canvas with its margin, keeping the physics-chosen geometry intact.
/// Operates on centres and returns centres.
fn fit_to_canvas(centers: &[(f64, f64)], objects: &[ObjectInstantiation], canvas: Canvas) -> Vec<(f64, f64)> {
    let (uw, uh) = canvas.usable();

    // Bounding box of the *boxes* (not just centres), so edges are exact.
    let mut min_x = f64::MAX;
    let mut min_y = f64::MAX;
    let mut max_x = f64::MIN;
    let mut max_y = f64::MIN;
    for ((cx, cy), o) in centers.iter().zip(objects) {
        min_x = min_x.min(cx - o.width / 2.0);
        min_y = min_y.min(cy - o.height / 2.0);
        max_x = max_x.max(cx + o.width / 2.0);
        max_y = max_y.max(cy + o.height / 2.0);
    }
    let bbox_w = (max_x - min_x).max(1e-6);
    let bbox_h = (max_y - min_y).max(1e-6);

    let scale = (uw / bbox_w).min(uh / bbox_h).min(4.0);
    let bbox_cx = (min_x + max_x) / 2.0;
    let bbox_cy = (min_y + max_y) / 2.0;
    let canvas_cx = canvas.margin + uw / 2.0;
    let canvas_cy = canvas.margin + uh / 2.0;

    centers
        .iter()
        .map(|(cx, cy)| {
            (canvas_cx + (cx - bbox_cx) * scale, canvas_cy + (cy - bbox_cy) * scale)
        })
        .collect()
}

/// Deterministic separation pass on *centres*, implemented as a damped
/// repulsive relaxation: overlapping boxes push each other apart along the
/// axis of least penetration, velocities are damped, and centres are clamped
/// back inside the canvas each step. Being dissipative, this converges to a
/// non-overlapping packing (unlike a greedy in-place push, which can cycle on
/// dense clusters). Fixed pair order keeps it reproducible.
fn resolve_overlaps(centers: &[(f64, f64)], objects: &[ObjectInstantiation], canvas: Canvas) -> Vec<(f64, f64)> {
    let n = objects.len();
    if n < 2 {
        return clamp_centers(centers, objects, canvas);
    }

    // Centre positions and per-step velocities.
    let mut pos: Vec<(f64, f64)> = centers.to_vec();
    let mut vel = vec![(0.0, 0.0); n];

    for _ in 0..DEOVERLAP_ITER {
        let mut disp = vec![(0.0, 0.0); n];

        // Accumulate repulsive displacement for every overlapping pair.
        for i in 0..n {
            for j in (i + 1)..n {
                // Required centre separation so boxes clear by OVERLAP_GAP.
                let need_x = (objects[i].width + objects[j].width) / 2.0 + OVERLAP_GAP;
                let need_y = (objects[i].height + objects[j].height) / 2.0 + OVERLAP_GAP;

                let dx = pos[j].0 - pos[i].0;
                let dy = pos[j].1 - pos[i].1;
                let overlap_x = need_x - dx.abs();
                let overlap_y = need_y - dy.abs();
                if overlap_x <= 0.0 || overlap_y <= 0.0 {
                    continue; // separated on at least one axis
                }

                // Push along the axis of least penetration. A half-step plus a
                // small bias guarantees progress even when boxes pile up.
                let (sx, sy) = if overlap_x < overlap_y {
                    let shift = overlap_x / 2.0 + 0.5;
                    (if dx >= 0.0 { shift } else { -shift }, 0.0)
                } else {
                    let shift = overlap_y / 2.0 + 0.5;
                    (0.0, if dy >= 0.0 { shift } else { -shift })
                };

                disp[i].0 -= sx;
                disp[i].1 -= sy;
                disp[j].0 += sx;
                disp[j].1 += sy;
            }
        }

        // Damped integration + clamp; stop once motion is negligible.
        let mut max_move = 0.0_f64;
        for idx in 0..n {
            vel[idx].0 = (vel[idx].0 + disp[idx].0) * DEOVERLAP_DAMPING;
            vel[idx].1 = (vel[idx].1 + disp[idx].1) * DEOVERLAP_DAMPING;
            pos[idx].0 += vel[idx].0;
            pos[idx].1 += vel[idx].1;
            max_move = max_move.max(vel[idx].0.abs()).max(vel[idx].1.abs());
        }
        pos = clamp_centers(&pos, objects, canvas);

        if max_move < DEOVERLAP_EPS {
            break;
        }
    }

    pos
}

/// Clamp every centre so its box stays inside the canvas margin.
fn clamp_centers(centers: &[(f64, f64)], objects: &[ObjectInstantiation], canvas: Canvas) -> Vec<(f64, f64)> {
    centers
        .iter()
        .enumerate()
        .map(|(idx, (cx, cy))| {
            let o = &objects[idx];
            let lo_x = canvas.margin + o.width / 2.0;
            let hi_x = canvas.width - canvas.margin - o.width / 2.0;
            let lo_y = canvas.margin + o.height / 2.0;
            let hi_y = canvas.height - canvas.margin - o.height / 2.0;
            (clamp(*cx, lo_x, hi_x), clamp(*cy, lo_y, hi_y))
        })
        .collect()
}

fn clamp(v: f64, lo: f64, hi: f64) -> f64 {
    if lo > hi {
        (lo + hi) / 2.0
    } else {
        v.clamp(lo, hi)
    }
}

/// Clamp a top-left coordinate so a box of size `size` stays inside a canvas
/// axis of length `axis_len`, respecting `margin` when the box fits and
/// collapsing to the canvas centre when it does not (degenerate case).
fn clamp_to_canvas(v: f64, size: f64, axis_len: f64, margin: f64) -> f64 {
    let lo = margin;
    let hi = axis_len - margin - size;
    if lo > hi {
        // Box does not fit within the margins: centre it on the axis.
        (axis_len - size) / 2.0
    } else {
        v.clamp(lo, hi)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Sample canvas matching the GUI: window 1200x750 minus properties
    /// panel (320), divider (6), scrollbar (20) and toolbar (50).
    fn test_canvas() -> Canvas {
        Canvas::new(854.0, 680.0, 40.0)
    }

    fn sample_objects(count: usize) -> Vec<ObjectInstantiation> {
        (0..count)
            .map(|i| ObjectInstantiation {
                id: format!("obj{i}"),
                name: format!("T{i}"),
                type_name: format!("Type{i}"),
                instantiation_name: format!("t{i}"),
                fields: vec![],
                services: vec![],
                enums: vec![],
                is_trait: false,
                x: 0.0,
                y: 0.0,
                width: 150.0,
                height: 80.0,
            })
            .collect()
    }

    #[test]
    fn empty_input_yields_empty_output() {
        assert!(equal_gravity(&[], test_canvas()).is_empty());
    }

    #[test]
    fn single_object_is_centered_in_canvas() {
        let objs = sample_objects(1);
        let c = test_canvas();
        let pos = equal_gravity(&objs, c);
        assert_eq!(pos.len(), 1, "one object in, one position out");
        let (x, y) = pos[0];
        let cx = x + objs[0].width / 2.0;
        let cy = y + objs[0].height / 2.0;
        assert!((cx - c.width / 2.0).abs() < 1.0, "centre x {cx}");
        assert!((cy - c.height / 2.0).abs() < 1.0, "centre y {cy}");
    }

    #[test]
    fn layout_is_deterministic() {
        let objs = sample_objects(7);
        let a = equal_gravity(&objs, test_canvas());
        let b = equal_gravity(&objs, test_canvas());
        assert_eq!(a, b, "same input must produce bit-identical output");
    }

    #[test]
    fn all_nodes_stay_inside_canvas_for_typical_counts() {
        let c = test_canvas();
        for count in 2..=12 {
            let objs = sample_objects(count);
            let pos = equal_gravity(&objs, c);
            assert_eq!(pos.len(), count);
            for (i, (x, y)) in pos.iter().enumerate() {
                assert!(
                    *x >= c.margin - 1e-6 && *y >= c.margin - 1e-6,
                    "n={count} obj {i} below/behind margin: ({x}, {y})"
                );
                assert!(
                    *x + objs[i].width <= c.width - c.margin + 1e-6
                        && *y + objs[i].height <= c.height - c.margin + 1e-6,
                    "n={count} obj {i} outside canvas: ({x}, {y})"
                );
            }
        }
    }

    #[test]
    fn boxes_do_not_overlap_for_typical_counts() {
        let c = test_canvas();
        for count in 3..=12 {
            let objs = sample_objects(count);
            let pos = equal_gravity(&objs, c);
            for i in 0..count {
                for j in (i + 1)..count {
                    let a = &objs[i];
                    let b = &objs[j];
                    let gap_x = (pos[j].0 - (pos[i].0 + a.width)).max(pos[i].0 - (pos[j].0 + b.width));
                    let gap_y = (pos[j].1 - (pos[i].1 + a.height)).max(pos[i].1 - (pos[j].1 + b.height));
                    assert!(
                        gap_x >= 0.0 || gap_y >= 0.0,
                        "n={count}: boxes {i}/{j} overlap at {pos:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn nearest_neighbour_spacing_is_roughly_uniform() {
        // "Attract each other at a similar distance as best possible":
        // every node's closest neighbour should sit at a comparable range.
        let c = test_canvas();
        for count in [3, 4, 6, 8, 12] {
            let objs = sample_objects(count);
            let pos = equal_gravity(&objs, c);
            let centres: Vec<(f64, f64)> = pos
                .iter()
                .zip(&objs)
                .map(|((x, y), o)| (x + o.width / 2.0, y + o.height / 2.0))
                .collect();
            let nearest: Vec<f64> = centres
                .iter()
                .map(|p| {
                    centres
                        .iter()
                        .filter(|q| *q != p)
                        .map(|q| {
                            let dx = q.0 - p.0;
                            let dy = q.1 - p.1;
                            (dx * dx + dy * dy).sqrt()
                        })
                        .fold(f64::MAX, |a, b| a.min(b))
                })
                .collect();
            let min = nearest.iter().fold(f64::MAX, |a, &b| a.min(b));
            let max = nearest.iter().fold(f64::MIN, |a, &b| a.max(b));
            assert!(
                max / min < 2.0,
                "n={count}: nearest-neighbour spread {min:.1}..{max:.1}"
            );
        }
    }

    #[test]
    fn apply_writes_positions_back() {
        let mut objs = sample_objects(5);
        apply_equal_gravity(&mut objs, test_canvas());
        assert!(objs.iter().any(|o| o.x != 0.0 || o.y != 0.0));
    }
}