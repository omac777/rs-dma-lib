# RUCD rs-dma-lib Test Suite: QA Analysis & Recommendations

Date: 2026-12-11 · Analyst: tests/QA lane (Jcode)
Scope: `rs-dma-lib` (pure Rust, no GUI). Verified against source at commit
`7489074` plus uncommitted type-internals changes (`src/diagram.rs`,
`src/rust_parser.rs`).

## 1. What the source actually does today (verified by reading)

| Module | State | Test-relevant facts |
|---|---|---|
| `diagram.rs` | Data model | `ObjectInstantiation` now carries `fields: Vec<RustField>`, `services: Vec<RustService>`, `enums: Vec<RustEnum>` (all `#[serde(default)]`). `RustType` carries the same triad; `version` bumped to "2.0". All new structs derive `PartialEq`, but `RucdProject` does NOT (tests compare field-by-field). |
| `io.rs` | 31 lines | `save_project` silently coerces the extension to `.rucd` but returns `()` so the caller cannot know the final path. `load_project` reads verbatim. Errors are `String`, never panic. |
| `history.rs` | 87 lines | Pure stack engine; returns `Action` values. Apply/invert logic lives in the GUI (`main.rs` ~lines 96 and ~158, two near-duplicate match blocks). Undo/redo semantics worth pinning: LIFO, redo clears on push, clear() drops both stacks. |
| `rust_parser.rs` | rewritten | Now parses structs, traits, `impl Foo` (merged by type name, same file only), and `Item::Enum` (attached by name or kept standalone). Gaps: cross-file impl merge is impossible today; `impl Trait for Foo` merges onto `Foo`; discriminants/generics ignored (by design, David's bound); field/return types rendered via `quote!` (spacing is an implementation detail). |
| GUI `main.rs` | consumer | `render_all` truncates with `take(10)` / `take(5)` / `take(9)` (lines 714/735/781). Data model is lossless; the defect is purely in the render binding. |

## 2. Delivered test files (all under `rs-dma-lib/tests/`, std only)

| File | Tests | Covers |
|---|---|---|
| `io_roundtrip.rs` | 9 | Full save/load round-trip incl. typed fields/services/enums; byte-stable double round-trip; extension coercion; serde defaults for legacy files; unknown-future-field tolerance; garbage/missing-file errors; unicode + extreme f64 values. |
| `history_engine.rs` | 7 | LIFO undo order, redo replay order, redo-clears-on-push branching, full undo/redo cycle identity, clear(), cascade payload preservation. Plus commented sketches for the recommended `apply_action`/`invert_action` lib extraction. |
| `take_cap_regression.rs` | 5 | Data-level regression for the silent-drop defect: 13 objects / 8 assocs / 12 msgs (over every cap) survive save/load; id uniqueness; cascade delete/undo losslessness; characterization constants for the current caps. |
| `rust_parser.rs` | 11 | Struct fields -> `RustField`; tuple-struct synthetic names; trait services (self skipped, const excluded); impl merge same-file; impl-for merges onto target; cross-file impl gap pinned; enum variant extraction; discriminants ignored; enum-not-dropped regression (would have caught the old parser's missing `Item::Enum` arm); mixed/broken files tolerated; empty dir. |
| `layout_physics.rs` | 12 | Targets the REAL `rs_dma_lib::layout` API (`equal_gravity`, `apply_equal_gravity`, `Canvas`) that landed mid-lane (commit 91efd65): bit-exact determinism, input immutability, count/order preservation, finiteness for degenerate box sizes, canvas bounds (skip when box cannot physically fit), no overlap up to n=13, extreme-density n=20 boundedness, nearest-neighbour spacing uniformity (n=3..13), permutation-invariant cluster SHAPE (sorted-set compare, 1px), re-layout fixed point, single-object centering, apply/pure-form equality. Complements the 7 unit tests inside src/layout.rs. |

Total: 43 tests across 5 integration files, plus 7 in-module unit tests in
src/layout.rs. No external test dependencies (no tempfile, no proptest,
no rstest); scratch dirs are std-only with pid+nanos+counter namespacing.

## 3. Highest-value findings for the team

1. **take(10) defect is render-only, and now regression-guarded.** The data
   model and serializer never dropped items; `render_all` did. The new
   ForEach models must be verified at the GUI level (render 13 objects,
   assert 13 visible), but the data-level invariant is now pinned by
   `take_cap_regression.rs` so any serializer regression (e.g. fixed
   obj1..obj10 keys) fails the lib gate immediately.
2. **`save_project` should return the final path** (`-> Result<PathBuf, String>`).
   Today callers must guess that `.rucd` was appended. Cheap API fix,
   testable immediately.
3. **Extract apply/invert from the GUI into the lib.** The duplicated match
   blocks in `main.rs` are the most likely source of undo/redo drift. The
   `history_engine.rs` sketches show exactly which tests to enable
   (`apply_then_invert_restores_project`,
   `delete_duck_type_invert_restores_cascade`) once that API exists.
4. **Physics layout landed mid-lane** (`src/layout.rs`, commits 91efd65 +
   6334fc7: centre-based n-body with de-overlap relaxation, grid fallback
   for dense/oversized clusters, margin-aware clamping, exact physics
   fixed point). Integration tests in
   `layout_physics.rs` now target the real API. Two properties that LOOK
   like requirements but are NOT satisfiable, documented so nobody
   re-introduces them as tests:
   - per-slot position equality under input permutation: ring seeding ties
     slot index to position and the relaxation is chaotic w.r.t.
     force-accumulation order (observed drift: hundreds of px). Only
     cluster SHAPE (sorted position set) is permutation-invariant.
   - box separation beyond ~12 nodes on the 854x680 canvas: at n=20
     (~52% area density) the de-overlap relaxation does not fully
     converge. Boundedness still holds; tests encode the density limit.
5. **Cross-file impl merging is a real ingestion gap** (pinned, not
   silently assumed): a struct in `a.rs` with its `impl` in `b.rs` loses
   the methods entirely. If "Ingest Rust" is used on real multi-file
   crates, expect empty service lists. Fix would be a two-pass ingest
   across the whole directory.
6. **Version field is "2.0" but no migration exists.** `load_project`
   tolerates old and new shapes today (serde defaults + unknown-field
   tolerance, both pinned by tests), but if a v2 field ever becomes
   REQUIRED (no `#[serde(default)]`), old files start failing to load.
   Keep `#[serde(default)]` on every new field or add explicit migration.
7. **Toolchain note:** workspace `AGENTS.md` mandates `cargo +nightly` and
   explicitly says never use mitts; the lane brief mentioned mitts. The
   gate below uses `cargo +nightly` per AGENTS.md.

## 4. Verification gate results

Toolchain: `cargo +nightly` (rustc 1.102.0-nightly, riscv64gc), per
AGENTS.md (which explicitly forbids mitts; the lane brief mentioned it).
Shared build directory caused heavy lock contention from concurrent
teammate builds; gates were re-run until clean.

Final gate on the delivered files:

| Step | Command | Result |
|---|---|---|
| check | `cargo +nightly check -p rs-dma-lib` | PASS (2 workspace-manifest warnings, pre-existing, unrelated) |
| clippy | `cargo +nightly clippy -p rs-dma-lib --all-targets` | PASS (1 lib warning: `unnecessary_map_or` in io.rs:10, teammate code; 0 test-file warnings after fix) |
| test | `cargo +nightly test -p rs-dma-lib` | see table below |

Per-suite results (confirmed on the final tree):

| Suite | Result |
|---|---|
| lib unit tests (src/layout.rs) | 7/7 pass |
| tests/io_roundtrip.rs | 9/9 pass |
| tests/history_engine.rs | 7/7 pass |
| tests/take_cap_regression.rs | 5/5 pass |
| tests/rust_parser.rs | 11/11 pass |
| tests/layout_physics.rs | 12/12 pass (after the fold-closure fix) |

Note: gate runs interleaved with teammate edits to src/layout.rs; the
module's own unit tests caught and fixed two real defects during the lane
(single-object centering off by the margin offset; box overlap at n=9 in
the first centre-based rewrite). Resolved in 6334fc7; the final gate on
the delivered tree (51 tests) is green.

## 5. Recommended minimal suite ordering for teammates

When the type-internals UI work lands, the merge order that keeps the gate
meaningful:

1. Land `rs-dma-lib` changes with this tests/ directory (gate: check+clippy+test).
2. Add the round-trip fixture for whatever exact JSON shape type-internals
   uses (`load_applies_serde_defaults_for_missing_optional_keys` is the
   template to extend).
3. `src/layout.rs` landed during this lane; keep it lib-only and pure.
   `layout_physics.rs` already targets the real API, so any future change
   to equal_gravity/apply_equal_gravity is gated immediately. Do NOT add
   the two unsatisfiable properties from finding 4 as tests.
4. Migrate the GUI to ForEach models; then add GUI-level tests (MCP-driven,
   per AGENTS.md) that render >10 objects and verify no silent drop.
