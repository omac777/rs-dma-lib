// rs-dma-lib/src/diagram.rs
//
// Source-of-truth data model for the RUCD collaboration diagram.
// All structs here are pure data — no Slint, no GUI, no I/O.
// Everything derives Serialize/Deserialize so we can round-trip
// through .json project files and (later) feed the SVG exporter.

use serde::{Deserialize, Serialize};

/// A basic attribute held by a duck-type, e.g. `host: String`.
///
/// `ty` is intentionally a plain string: David's bound is "basic
/// attributes" only, so we never need a real type system here.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RustField {
    pub name: String,
    #[serde(default)]
    pub ty: String,
}

impl RustField {
    /// A name-only attribute, e.g. from the wizard's comma-separated input.
    pub fn named(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            ty: String::new(),
        }
    }
}

/// A basic service (method) exposed by a duck-type, e.g. `connect(host) -> bool`.
///
/// `params` and `return_ty` are plain strings; `return_ty` may be empty
/// for services that return nothing.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RustService {
    pub name: String,
    #[serde(default)]
    pub params: Vec<String>,
    #[serde(default)]
    pub return_ty: String,
}

impl RustService {
    /// A name-only service, e.g. from the wizard's comma-separated input.
    pub fn named(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            params: Vec::new(),
            return_ty: String::new(),
        }
    }
}

/// A basic enumeration carried inside a type, e.g. `Status { Ok, Err }`.
///
/// Per David's complexity bound: variants are names only, no
/// discriminants, generics, or attributes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RustEnum {
    pub name: String,
    #[serde(default)]
    pub variants: Vec<String>,
}

/// A "duck-type" placed on the collaboration canvas.
///
/// The name honours David's design philosophy: a type is defined by
/// the fields it holds and the services it exposes, not by a rigid
/// inheritance hierarchy.  The `instantiation_name` is the runtime
/// handle other duck-types use when calling its services
/// (e.g. "A", "B", "my_cache").
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ObjectInstantiation {
    pub id: String,

    /// Display name shown on the canvas, e.g. "A: App"
    pub name: String,

    /// The type itself, e.g. "App", "Database", "Cache"
    pub type_name: String,

    /// The runtime instantiation name, e.g. "A", "B", "C"
    #[serde(default)]
    pub instantiation_name: String,

    /// Attributes this duck-type holds, e.g. [host: String, port: u16]
    #[serde(default)]
    pub fields: Vec<RustField>,

    /// Services (methods) this duck-type exposes,
    /// e.g. [connect(host) -> bool, disconnect()]
    #[serde(default)]
    pub services: Vec<RustService>,

    /// Basic enumerations defined inside this duck-type,
    /// e.g. [Status { Ok, Err }]
    #[serde(default)]
    pub enums: Vec<RustEnum>,

    /// True when the underlying type is a Rust trait (for future ingestion)
    #[serde(default)]
    pub is_trait: bool,

    // --- canvas geometry ---
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// A straight association line between two duck-types on the canvas.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Association {
    pub id: String,
    pub source_id: String,
    pub target_id: String,
}

/// A numbered message (service call) rendered along an association line.
/// `sequence_number` is the requirement identity, not a display index: a dotted
/// path such as `3`, `3.2`, or `1.2.3.4.5.6` that a requirements traceability
/// matrix cites from other documents. It is chosen once when the requirement is
/// elicited and is expected to survive reordering, so nothing here rewrites it
/// automatically. The stack offset for the label is derived from list position
/// instead, so order can be corrected without retiring a number.
///
/// `trace` carries the RTM columns worth having inside a diagram and nothing
/// more; the wider matrix (test results, sign-off) belongs in the tool that
/// owns testing. Every field defaults, so a .rucd file written before this
/// existed still loads unchanged.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Message {
    pub id: String,
    pub association_id: String,
    pub sequence_number: String,
    pub service_name: String,
    pub source_object_id: String,
    pub target_object_id: String,
    #[serde(default)]
    pub trace: Traceability,
}

/// One recorded correction: a message moved in the requirement order while
/// keeping its identity. This is the audit trail that makes a reorder safe to
/// make. Without it, a corrected diagram and a mis-ordered one are
/// indistinguishable to anyone reading the file six months later.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TraceRevision {
    /// The dotted identity, unchanged by the move. Held here as well as on the
    /// message so the entry still reads correctly if the message is deleted.
    #[serde(default)]
    pub spec_number: String,
    /// 1-based position in the requirement order before and after the move.
    #[serde(default)]
    pub from_position: usize,
    #[serde(default)]
    pub to_position: usize,
    /// Seconds since the Unix epoch at the time of the correction, or 0 when the
    /// clock was unavailable. Stored raw rather than pre-formatted so the value
    /// stays comparable and the display format remains a view concern.
    ///
    /// Defaulted so a hand-edited or partially written entry still loads. A
    /// correction with no date is still the fact that matters most: that someone
    /// decided the order was wrong.
    #[serde(default)]
    pub at_unix: i64,
}

/// The requirements-traceability record attached to a message.
///
/// Modelled on the RTM row from the requirements-traceability practice, limited
/// to the columns this tool can actually stand behind. Two are deliberately
/// absent: priority and test results. Priority is elicitation context that
/// belongs with the requirement source, and a test result claimed by a diagram
/// editor is an assertion nothing in this tool has evidence for.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Traceability {
    /// The number this requirement was originally elicited as, once set never
    /// overwritten. This is what lets a citation in an older document still
    /// resolve: re-issuing a requirement under a new number without keeping the
    /// old one silently orphans every reference to it. A requirement that has
    /// never been re-issued leaves this empty, so the absence of a value here is
    /// itself the statement "still its original number".
    #[serde(default)]
    pub elicited_id: String,
    /// Where the requirement came from, e.g. "Interview 2026-11-04, AP-clerk".
    #[serde(default)]
    pub source: String,
    /// Why the requirement exists, in the requester's terms.
    #[serde(default)]
    pub rationale: String,
    /// Name typed as the person accountable. An assertion by the diagram author,
    /// not a signature: nothing here binds it to a real person or a moment.
    #[serde(default)]
    pub owner: String,
    /// Life-cycle state. Free text on purpose: teams use different vocabularies
    /// and a fixed enum here would force a mapping nobody asked for. User-asserted;
    /// does not raise the stage.
    #[serde(default)]
    pub status: String,
    /// Where the design that satisfies it is written up, e.g. "Blueprint 4.2.1".
    /// A pointer the author records; the tool never opens it.
    #[serde(default)]
    pub design_ref: String,
    /// Pointer to the verification intended to prove this, e.g. a test-case id.
    /// The tool records the pointer, never the result.
    #[serde(default)]
    pub test_ref: String,
    /// Corrections to this message's position, oldest first.
    #[serde(default)]
    pub revisions: Vec<TraceRevision>,
}

/// How far a requirement is traced, as a stage rather than a score.
///
/// Named *stage*, not level, on purpose. A CMMI maturity level is the outcome of
/// a formal appraisal by an accredited appraiser; nothing in this tool resembles
/// that. What is borrowed here is only the staging discipline: a stage is held
/// solely when every stage below it is held, and it is computed from recorded
/// evidence rather than declared.
///
/// There is no stage above `Tested`. A top rung gated on `owner` + `status` would
/// break strict staging, since neither is downstream of a test reference, and
/// could be reached by typing two short words - a self-declared score wearing a
/// derived label. Acceptance belongs to whoever signs for the requirement, not to
/// a diagram.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TraceStage {
    /// Only the dotted identity and the call exist.
    #[default]
    Unrecorded = 0,
    /// Something records where the requirement came from.
    Sourced = 1,
    /// Plus a pointer to the design that satisfies it.
    Designed = 2,
    /// Plus a pointer to the verification intended to prove it.
    Tested = 3,
}

impl TraceStage {
    /// The highest reachable stage, for `n of max` display.
    pub const MAX_NUMBER: u8 = 3;

    /// How many stages exist. Used to size the distribution array so adding a stage
    /// cannot silently leave it out of the histogram: the write site indexes by
    /// `number()`, so a mismatch would be an out-of-bounds panic rather than a bug
    /// someone notices in a report.
    pub const COUNT: usize = 4;

    pub fn number(self) -> u8 {
        self as u8
    }

    /// The one next thing to record, phrased as an action.
    ///
    /// A bare stage number reads as a grade, and a grade with no way to improve it
    /// gets switched off. Every surface that shows a stage shows this alongside it.
    pub fn next_step(self) -> &'static str {
        match self {
            TraceStage::Unrecorded => "record where this requirement came from",
            TraceStage::Sourced => "record the design that satisfies it",
            TraceStage::Designed => "record a test-case reference for it",
            TraceStage::Tested => "all references recorded",
        }
    }
}

impl Traceability {
    /// True when a reference field holds something that can actually be followed.
    ///
    /// Whitespace alone buys nothing: without the trim, a stray space would raise a
    /// stage and the ladder would reward noise.
    ///
    /// A denylist is deliberate, not cosmetic. The stage is only a statement about
    /// the record, but the UI's next-step field pre-fills the current value and
    /// says "record a test-case reference for it", which is a direct invitation to
    /// type `TBD` to make the number go up. Since the diagram headline is the
    /// *minimum* over rows, one stub row caps a diagram, and a paste of `TBD` into
    /// every reference column would report a whole diagram as fully traced. That is
    /// the exact failure this measure exists to prevent, so a placeholder is treated
    /// as no reference at all rather than as a cheap win.
    fn filled(value: &str) -> bool {
        let v = value.trim();
        if v.len() < 2 {
            return false;
        }
        !matches!(
            v.to_ascii_lowercase().as_str(),
            "tbd"
                | "todo"
                | "n/a"
                | "na"
                | "none"
                | "null"
                | "nil"
                | "xxx"
                | "xxx."
                | "?"
                | "??"
                | "???"
                | "-"
                | "--"
                | "."
                | ".."
                | "pending"
                | "unknown"
                | "temp"
                | "test"
        )
    }

    fn has_source(&self) -> bool {
        Self::filled(&self.source)
    }
    fn has_design(&self) -> bool {
        Self::filled(&self.design_ref)
    }
    fn has_test(&self) -> bool {
        Self::filled(&self.test_ref)
    }
}

/// The project's traceability: one derived headline stage plus the evidence
/// behind it.
///
/// The headline is the *minimum* stage across requirements, which is what forces
/// attention onto the weakest rows rather than advertising the best. That has a
/// consequence worth stating plainly: one untraced requirement pins the whole
/// diagram, and a display-only requirement with no verification caps it forever.
/// Both are intended. A per-row blocker list alongside the headline is what makes
/// the cap actionable instead of discouraging.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TraceReport {
    /// Highest stage every requirement reaches, or `Unrecorded` when empty.
    pub stage: TraceStage,
    /// Requirements per stage, index 0..=3, sized from the enum so a new stage cannot
    /// be added without the histogram accounting for it.
    pub distribution: [usize; TraceStage::COUNT],
    pub total: usize,
    /// How many rows sit at the headline stage, i.e. how many are holding the
    /// diagram there. Always at least 1 once the diagram has a message.
    pub blocking_rows: usize,
    /// The identity of the first row at the headline stage: a named place to
    /// start, since a count alone does not say what to open.
    pub blocking_requirement: String,
    pub coverage: TraceCoverage,
    /// One row per requirement, in order.
    pub rows: Vec<TraceRow>,
}

/// One RTM row, as it appears in the file and in the Properties table.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TraceRow {
    /// 1-based position in the requirement order. Deliberately separate from
    /// `spec_number`: a correction changes this without retiring that.
    pub position: usize,
    pub spec_number: String,
    pub service_name: String,
    pub stage: TraceStage,
    pub source: String,
    pub design_ref: String,
    pub test_ref: String,
    pub owner: String,
    pub status: String,
    pub rationale: String,
    pub corrections: usize,
    /// Corrections as `from>to` text, oldest last, so the audit trail survives
    /// being read outside the app.
    pub history: Vec<String>,
}

impl Message {
    /// True once this requirement has had its order corrected at least once.
    pub fn is_corrected(&self) -> bool {
        !self.trace.revisions.is_empty()
    }

    /// The staged traceability stage this requirement's record supports.
    ///
    /// Staged strictly: a stage is held only when every stage below it is held, so
    /// a requirement that points at a test case but never at a design sits at 1,
    /// not 3. Letting the highest filled field win would report the file as more
    /// traced than it is and hide exactly the gaps a matrix exists to surface.
    ///
    /// The stage describes the *record*, never the world. It says a reference is
    /// written down, not that the design exists or the test passed.
    pub fn trace_stage(&self) -> TraceStage {
        if !self.trace.has_source() {
            return TraceStage::Unrecorded;
        }
        if !self.trace.has_design() {
            return TraceStage::Sourced;
        }
        if !self.trace.has_test() {
            return TraceStage::Designed;
        }
        TraceStage::Tested
    }
}

/// How much of the traceability chain the project actually has.
///
/// Counts only, never a verdict. A diagram tool can see whether a requirement
/// has a source or a verification pointer recorded; it cannot see whether that
/// verification passed, so this type deliberately has no field that would read
/// like a go/no-go sign-off.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TraceCoverage {
    pub total: usize,
    pub with_source: usize,
    pub with_rationale: usize,
    pub with_owner: usize,
    pub with_status: usize,
    pub with_design_ref: usize,
    pub with_test_ref: usize,
    /// Messages whose order has been corrected at least once.
    pub corrected: usize,
    /// Total recorded corrections, which can exceed `corrected`.
    pub revision_count: usize,
    /// Dotted identities claimed by more than one message: a broken RTM, since
    /// a number two requirements share traces to neither.
    pub duplicate_ids: usize,
    /// Rows involved in a shared identity, i.e. the surplus copies. Three rows all
    /// numbered `4` give `duplicate_ids = 1` but `surplus_rows = 2`, because two of
    /// those rows have no valid identity. For sign-off the number that matters is
    /// how many *rows* cannot be trusted, not how many names collide, so both are
    /// reported rather than one being inferred.
    pub surplus_rows: usize,
    /// Rows whose identity is blank once trimmed. A requirement with no identity at
    /// all is a different defect from a collision and must not be lumped into
    /// `duplicate_ids`: two blank ids "collide" but the real problem is absence.
    pub unnamed_requirements: usize,
    /// Citation strings that more than one row answers to. This is wider than
    /// `duplicate_ids`, because a renumbered row keeps its original number in
    /// `elicited_id`: rows can carry unique dotted numbers and still both respond to
    /// the same citation, which is exactly the case an external document hits.
    pub ambiguous_citations: usize,
}

/// A Rust type or trait discovered by the source-code ingestion pass.
/// Kept for forward-compatibility with the "Ingest Rust" workflow.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RustType {
    pub name: String,
    pub is_trait: bool,
    pub fields: Vec<RustField>,
    pub services: Vec<RustService>,
    #[serde(default)]
    pub enums: Vec<RustEnum>,
    pub source_file: String,
}

/// The canonical spelling of a dotted requirement id, or the trimmed input when it is
/// not a well-formed id.
///
/// Identity has to be compared on the number rather than on how it was typed:
/// `"1. 02"`, `"01.2"` and `"1.2"` all name the same requirement, and treating them as
/// three different strings is what lets two rows claim one identity while each looks
/// free. Valid components are re-joined without padding; anything that is not a
/// dot-separated list of positive integers falls back to a trimmed comparison, so a
/// hand-written id from an older file still matches itself.
pub fn canonical_spec_number(s: &str) -> String {
    let trimmed = s.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let parts: Vec<&str> = trimmed.split('.').collect();
    let mut out = String::with_capacity(trimmed.len());
    for p in &parts {
        let p = p.trim();
        if p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit()) {
            return trimmed.to_string();
        }
        match p.parse::<u64>() {
            Ok(n) if n > 0 => {
                if !out.is_empty() {
                    out.push('.');
                }
                out.push_str(&n.to_string());
            }
            _ => return trimmed.to_string(),
        }
    }
    out
}

/// The current `.rucd` schema label written into new projects.
pub const CURRENT_VERSION: &str = "2.1";

/// What `RucdProject::version` falls back to when a file omits it. Older files
/// carry `2.0`; both load unchanged because every added field is defaulted.
fn default_version() -> String {
    CURRENT_VERSION.to_string()
}

/// Title used when a file carries none. Naming a diagram is not worth losing it.
fn default_name() -> String {
    "untitled".to_string()
}

/// The entire .rucd project — the single serialisable unit that
/// gets saved to / loaded from a .json file.
///
/// Every field is defaulted. The collections are all empty-safe and nothing
/// branches on `version`, so a hand-edited or older file that omits one of them
/// should load with that part empty rather than refuse to open: the alternative is
/// losing a diagram over a missing line, which is strictly worse than an honest
/// "no objects yet".
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RucdProject {
    #[serde(default = "default_name")]
    pub name: String,
    /// Schema label. Defaulted so a file that omits it still loads: nothing
    /// branches on the value, so refusing to open a diagram over one missing
    /// string would only cost the user their work.
    #[serde(default = "default_version")]
    pub version: String,
    #[serde(default)]
    pub objects: Vec<ObjectInstantiation>,
    #[serde(default)]
    pub associations: Vec<Association>,
    #[serde(default)]
    pub messages: Vec<Message>,
    #[serde(default)]
    pub ingested_types: Vec<RustType>,
    /// The RTM as a whole, written out for the reader who opens the file in a
    /// text editor or diffs two revisions of it, rather than reconstructing the
    /// matrix from per-message records.
    ///
    /// Derived data, and treated as such. It is written for the reader who opens
    /// the file in a text editor or diffs two revisions of it, and recomputed on
    /// every save, so it can never disagree with the messages it summarises.
    ///
    /// `skip_deserializing` is deliberate and load-bearing: the snapshot embeds
    /// `TraceStage` variant names, so deserialising it would make a future rename
    /// of those variants turn every file carrying the field into an unopenable
    /// one. It is still *written*, because a reader who diffs two `.rucd` files
    /// needs to see the matrix in the file. Ignoring the stored value on read costs
    /// nothing, because the field is derived and `load_project` recomputes it. The
    /// messages remain the source of truth.
    #[serde(skip_deserializing)]
    pub derived_trace: TraceReport,
}

impl RucdProject {
    pub fn new(name: &str) -> Self {
        Self {
            name: name.to_string(),
            version: CURRENT_VERSION.to_string(),
            objects: Vec::new(),
            associations: Vec::new(),
            messages: Vec::new(),
            ingested_types: Vec::new(),
            derived_trace: TraceReport::default(),
        }
    }

    /// Find the requirement a citation points at, by either its current dotted
    /// identity or the number it was originally elicited under.
    ///
    /// This is what makes `elicited_id` more than a recorded string: a reader holding
    /// a number from an older document can resolve it to the row that now carries a
    /// different one. Comparison is on the canonical spelling (see
    /// [`canonical_spec_number`]), so a citation written `1. 02` resolves to the row
    /// stored as `1.2` rather than silently missing it.
    pub fn find_by_citation(&self, citation: &str) -> Option<&Message> {
        let want = canonical_spec_number(citation);
        if want.is_empty() {
            return None;
        }
        self.messages.iter().find(|m| {
            canonical_spec_number(&m.sequence_number) == want
                || canonical_spec_number(&m.trace.elicited_id) == want
        })
    }

    /// True when `citation` resolves to more than one row, i.e. the diagram has an
    /// ambiguous identifier. A number two rows answer to traces to neither, so this
    /// is a defect worth naming rather than silently returning the first match.
    pub fn citation_is_ambiguous(&self, citation: &str) -> bool {
        let want = canonical_spec_number(citation);
        if want.is_empty() {
            return false;
        }
        self.messages
            .iter()
            .filter(|m| {
                canonical_spec_number(&m.sequence_number) == want
                    || canonical_spec_number(&m.trace.elicited_id) == want
            })
            .count()
            > 1
    }

    /// Record that `message_id` moved from one position in the requirement order
    /// to another, and return the revision so the caller can undo it. `None` when
    /// the id is unknown or nothing moved.
    ///
    /// This is the only place a reorder is allowed to write trace data, and it
    /// never touches `sequence_number`: the position changes, the identity does
    /// not. `at_unix` is passed in rather than read here so the data model stays
    /// free of the clock and tests stay deterministic.
    pub fn record_reorder(
        &mut self,
        message_id: &str,
        from_position: usize,
        to_position: usize,
        at_unix: i64,
    ) -> Option<TraceRevision> {
        if from_position == to_position {
            return None;
        }
        let message = self.messages.iter_mut().find(|m| m.id == message_id)?;
        let revision = TraceRevision {
            spec_number: message.sequence_number.clone(),
            from_position,
            to_position,
            at_unix,
        };
        message.trace.revisions.push(revision.clone());
        Some(revision)
    }

    /// Re-attach an exact revision, used by redo after undo removed it. Pushed
    /// rather than recomputed so the timestamp survives the round trip; making
    /// redo stamp a new time would rewrite history on every undo/redo cycle.
    pub fn add_reorder(&mut self, message_id: &str, revision: &TraceRevision) -> bool {
        let Some(message) = self.messages.iter_mut().find(|m| m.id == message_id) else {
            return false;
        };
        message.trace.revisions.push(revision.clone());
        true
    }

    /// Remove one exact revision, used by undo. Matched by value and taken from
    /// the newest end, because the message may legitimately hold two identical
    /// entries (the same requirement moved 3>1 twice) and a plain pop would
    /// remove whichever happened to be last rather than the one being undone.
    pub fn remove_reorder(&mut self, message_id: &str, revision: &TraceRevision) -> bool {
        let Some(message) = self.messages.iter_mut().find(|m| m.id == message_id) else {
            return false;
        };
        if let Some(idx) = message.trace.revisions.iter().rposition(|r| r == revision) {
            message.trace.revisions.remove(idx);
            return true;
        }
        false
    }

    /// The traceability rows, in requirement order, as (position, id, line).
    /// Order and identity are the two columns that must be allowed to disagree,
    /// since a correction changes one without retiring the other.
    pub fn traceability_rows(&self) -> Vec<(usize, String, String, bool)> {
        self.messages
            .iter()
            .enumerate()
            .map(|(i, m)| {
                (
                    i + 1,
                    m.sequence_number.clone(),
                    m.service_name.clone(),
                    m.is_corrected(),
                )
            })
            .collect()
    }

    /// How much of the traceability chain is filled in, plus any duplicate
    /// identities. Computed on demand so it can never drift from the messages.
    ///
    /// The three fields that raise a stage (`source`, `design_ref`, `test_ref`)
    /// deliberately use the same test the stage uses, so a report can never say
    /// "100% have a test reference" while no row reaches `Tested`. `rationale`,
    /// `owner` and `status` are stage-neutral descriptions, so for those a cell
    /// merely needs to hold text.
    pub fn trace_coverage(&self) -> TraceCoverage {
        // Live dotted identity (canonical spelling) -> rows claiming it.
        let mut seen: std::collections::BTreeMap<String, usize> = Default::default();
        // Citation string -> rows it resolves to, counting live ids and superseded
        // aliases together. Also canonical, so identity arithmetic agrees with
        // `find_by_citation` instead of disagreeing with it on spelling.
        let mut citations: std::collections::BTreeMap<String, usize> = Default::default();
        let mut c = TraceCoverage {
            total: self.messages.len(),
            ..Default::default()
        };
        for m in &self.messages {
            let t = &m.trace;
            if t.has_source() {
                c.with_source += 1;
            }
            if !t.rationale.trim().is_empty() {
                c.with_rationale += 1;
            }
            if !t.owner.trim().is_empty() {
                c.with_owner += 1;
            }
            if !t.status.trim().is_empty() {
                c.with_status += 1;
            }
            if t.has_design() {
                c.with_design_ref += 1;
            }
            if t.has_test() {
                c.with_test_ref += 1;
            }
            if !t.revisions.is_empty() {
                c.corrected += 1;
            }
            c.revision_count += t.revisions.len();
            let key = canonical_spec_number(&m.sequence_number);
            // A blank identity is counted as absence, not as a collision. Grouping it
            // with duplicates would hide the real defect and leave
            // `blocking_requirement` rendering as an empty string.
            if key.is_empty() {
                c.unnamed_requirements += 1;
            } else {
                *seen.entry(key.clone()).or_insert(0) += 1;
            }
            // Citations include superseded numbers, since that is what an older
            // document quotes: a row renumbered from 3 to 4 makes "3" a live citation
            // that another row could also answer to.
            let alias = m.trace.elicited_id.trim();
            if !alias.is_empty() {
                let canonical_alias = canonical_spec_number(alias);
                if canonical_alias != key {
                    *citations.entry(canonical_alias).or_insert(0) += 1;
                }
            }
            if !key.is_empty() {
                *citations.entry(key).or_insert(0) += 1;
            }
        }
        c.duplicate_ids = seen.values().filter(|n| **n > 1).count();
        // Surplus copies, i.e. rows that lost the identity contest: n rows sharing one
        // id contribute n-1. Summing over colliding ids only, so unique rows and blank
        // rows are excluded (a blank row has no id to share).
        c.surplus_rows = seen.values().filter(|n| **n > 1).sum::<usize>() - c.duplicate_ids;
        c.ambiguous_citations = citations.values().filter(|n| **n > 1).count();
        c
    }

    /// The whole traceability report: one derived stage for the diagram plus the
    /// rows and counts that justify it.
    ///
    /// The project stage is the *minimum* across requirements, which is the staged
    /// rule: averaging or taking the maximum would let one well documented
    /// requirement carry an entire diagram, and the requirements that are not
    /// traced are precisely the ones the report exists to find.
    ///
    /// The headline is always reported together with `blocking_rows` and
    /// `blocking_requirement`. A minimum with no pointer to what is holding it
    /// reads as a verdict and invites the feature to be switched off.
    pub fn trace_report(&self) -> TraceReport {
        let coverage = self.trace_coverage();
        if self.messages.is_empty() {
            return TraceReport {
                coverage,
                ..Default::default()
            };
        }
        let mut report = TraceReport {
            coverage,
            total: self.messages.len(),
            ..Default::default()
        };
        report.stage = self
            .messages
            .iter()
            .map(Message::trace_stage)
            .min()
            .unwrap_or(TraceStage::Unrecorded);
        for (i, m) in self.messages.iter().enumerate() {
            let stage = m.trace_stage();
            report.distribution[stage.number() as usize] += 1;
            if stage == report.stage {
                report.blocking_rows += 1;
                if report.blocking_requirement.is_empty() {
                    // A row with no identity is still the thing holding the diagram,
                    // and an empty string renders as nothing to act on. Name it by
                    // position instead, marked so the reader knows the position is
                    // standing in for a missing id rather than being the citation.
                    let id = m.sequence_number.trim();
                    report.blocking_requirement = if id.is_empty() {
                        format!("row {} (no id)", i + 1)
                    } else {
                        id.to_string()
                    };
                }
            }
            report.rows.push(TraceRow {
                position: i + 1,
                spec_number: m.sequence_number.clone(),
                service_name: m.service_name.clone(),
                stage,
                source: m.trace.source.clone(),
                design_ref: m.trace.design_ref.clone(),
                test_ref: m.trace.test_ref.clone(),
                owner: m.trace.owner.clone(),
                status: m.trace.status.clone(),
                rationale: m.trace.rationale.clone(),
                corrections: m.trace.revisions.len(),
                history: m
                    .trace
                    .revisions
                    .iter()
                    .map(|r| format!("{}>{}", r.from_position, r.to_position))
                    .collect(),
            });
        }
        report
    }
}

/// Convenience alias so the rest of the codebase (and future docs)
/// can use David's preferred terminology.
pub type DuckType = ObjectInstantiation;
