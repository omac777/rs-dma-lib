//! Requirements-traceability behaviour: staged derivation, the diagram-wide
//! minimum, reorder corrections, and persistence.
//!
//! These tests exist because the staging rules are the part of the model a reader
//! cannot check by eye. A stage is a claim about a record, and if the derivation is
//! wrong the whole RTM feature quietly reports something untrue.

use rs_dma_lib::diagram::{Message, RucdProject, TraceRevision, TraceStage};
use rs_dma_lib::io::{load_project, save_project};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static COUNTER: AtomicU64 = AtomicU64::new(0);

/// Unique scratch dir per test; std-only substitute for the tempfile crate.
fn scratch_dir(tag: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "rucd-trace-{tag}-{}-{}",
        std::process::id(),
        (nanos % 1_000_000) + (n as u128)
    ));
    fs::create_dir_all(&dir).expect("create scratch dir");
    dir
}

fn msg(id: &str, spec: &str) -> Message {
    Message {
        id: id.to_string(),
        association_id: "a1".to_string(),
        sequence_number: spec.to_string(),
        service_name: format!("svc{id}"),
        source_object_id: "o1".to_string(),
        target_object_id: "o2".to_string(),
        trace: Default::default(),
    }
}

fn staged(id: &str, spec: &str, source: &str, design: &str, test: &str) -> Message {
    let mut m = msg(id, spec);
    m.trace.source = source.to_string();
    m.trace.design_ref = design.to_string();
    m.trace.test_ref = test.to_string();
    m
}

#[test]
fn stage_is_derived_from_recorded_references_only() {
    assert_eq!(msg("m", "1").trace_stage(), TraceStage::Unrecorded);
    assert_eq!(
        staged("m", "1", "Interview 2026-11-04", "", "").trace_stage(),
        TraceStage::Sourced
    );
    assert_eq!(
        staged("m", "1", "Interview", "Blueprint 4.2.1", "").trace_stage(),
        TraceStage::Designed
    );
    assert_eq!(
        staged("m", "1", "Interview", "Blueprint 4.2.1", "TC-77").trace_stage(),
        TraceStage::Tested
    );
}

#[test]
fn staging_is_strict_a_higher_pointer_alone_does_not_skip() {
    // A test reference with no design above it must not buy the test stage. This is
    // the whole staged discipline: skipping a rung is how a matrix starts lying.
    assert_eq!(
        staged("m", "1", "Interview", "", "TC-77").trace_stage(),
        TraceStage::Sourced
    );
    assert_eq!(
        staged("m", "1", "", "Blueprint 4.2.1", "TC-77").trace_stage(),
        TraceStage::Unrecorded,
        "design and test with no source still has no source"
    );
}

#[test]
fn whitespace_and_owner_status_buy_nothing() {
    // A stray space in a field must not raise a stage, or the ladder rewards noise.
    let mut m = msg("m", "1");
    m.trace.source = "   ".to_string();
    m.trace.design_ref = "\t".to_string();
    m.trace.test_ref = " ".to_string();
    assert_eq!(m.trace_stage(), TraceStage::Unrecorded);

    // owner/status are user-asserted and deliberately outside the ladder: typing two
    // short words cannot manufacture a stage.
    let mut m = staged("m", "1", "Interview", "Blueprint", "TC-77");
    m.trace.owner = "Someone".to_string();
    m.trace.status = "Accepted".to_string();
    assert_eq!(
        m.trace_stage(),
        TraceStage::Tested,
        "still capped at Tested"
    );
}

#[test]
fn empty_diagram_has_no_stage_and_says_so() {
    let p = RucdProject::new("empty");
    let r = p.trace_report();
    assert_eq!(r.total, 0);
    assert_eq!(r.stage, TraceStage::Unrecorded);
    assert_eq!(r.blocking_rows, 0, "nothing can be holding up nothing");
    assert!(r.blocking_requirement.is_empty());
    assert!(r.rows.is_empty());
}

#[test]
fn project_stage_is_the_minimum_not_the_best_row() {
    // One untraced requirement pins the diagram. Averaging or max would let a single
    // well-documented row carry the whole diagram, hiding the rows that need work.
    let mut p = RucdProject::new("test");
    p.messages = vec![
        staged("m1", "1", "Interview", "Blueprint", "TC-1"),
        staged("m2", "2", "Interview", "Blueprint", "TC-2"),
        staged("m3", "3", "Interview", "", ""),
    ];
    let r = p.trace_report();
    assert_eq!(r.stage, TraceStage::Sourced);
    assert_eq!(r.distribution, [0, 1, 0, 2]);
    // The blocker count is the number of rows AT the headline, not above it: it says
    // who is holding the diagram down, which is the actionable figure.
    assert_eq!(r.blocking_rows, 1);
    assert_eq!(r.blocking_requirement, "3");
    assert_eq!(r.total, 3);
}

#[test]
fn blocking_rows_is_not_the_total() {
    // Regression: `at_level` used to count every row, because it compared
    // `level >= min`, which is true for all rows. That made the headline claim that
    // everything sat at the top stage.
    let mut p = RucdProject::new("test");
    p.messages = vec![
        msg("m1", "1"),
        staged("m2", "2", "Interview", "Blueprint", "TC-2"),
        staged("m3", "3", "Interview", "Blueprint", "TC-3"),
    ];
    let r = p.trace_report();
    assert_eq!(r.stage, TraceStage::Unrecorded);
    assert_eq!(
        r.blocking_rows, 1,
        "only the unrecorded row holds the diagram"
    );
    assert_ne!(r.blocking_rows, r.total);
    assert_eq!(r.blocking_requirement, "1");
}

#[test]
fn rows_keep_position_and_identity_as_separate_columns() {
    // Position and spec number must be able to disagree; that disagreement is the
    // evidence that a correction happened without retiring an identity.
    let mut p = RucdProject::new("test");
    p.messages = vec![staged("m1", "7.2", "Interview", "Blueprint", "TC-7")];
    p.record_reorder("m1", 3, 1, 1_700_000_000)
        .expect("a real move records");
    let r = p.trace_report();
    assert_eq!(r.rows.len(), 1);
    let row = &r.rows[0];
    assert_eq!(row.position, 1, "list position");
    assert_eq!(row.spec_number, "7.2", "identity is untouched by position");
    assert_eq!(row.corrections, 1);
    assert_eq!(row.history, vec!["3>1".to_string()]);
    assert_eq!(row.stage, TraceStage::Tested);
}

#[test]
fn reorder_records_a_correction_and_keeps_every_identity() {
    let mut p = RucdProject::new("test");
    p.messages = vec![msg("m1", "1"), msg("m2", "2.1"), msg("m3", "3")];
    // Keyed by id: comparing the list in order would be testing the order, which is
    // exactly what a reorder is allowed to change.
    let identities = |p: &RucdProject| -> Vec<(String, String)> {
        p.messages
            .iter()
            .map(|m| (m.id.clone(), m.sequence_number.clone()))
            .collect()
    };
    let before = identities(&p);

    p.record_reorder("m2", 2, 1, 1_700_000_000)
        .expect("a real move records");
    p.messages.swap(0, 1);

    // Order changed (m2 now leads), so a positional comparison would differ here.
    let after = identities(&p);
    assert_eq!(
        after.iter().find(|(id, _)| id == "m2").map(|(_, s)| s),
        before.iter().find(|(id, _)| id == "m2").map(|(_, s)| s),
        "the moved message keeps its own identity"
    );
    let mut sorted_after = after.clone();
    sorted_after.sort();
    let mut sorted_before = before;
    sorted_before.sort();
    assert_eq!(sorted_after, sorted_before, "no message was renumbered");
    assert_eq!(
        p.messages.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(),
        ["m2", "m1", "m3"],
        "the vector order did change"
    );
    let moved = p.messages.iter().find(|m| m.id == "m2").unwrap();
    assert_eq!(moved.trace.revisions.len(), 1);
    let rev = &moved.trace.revisions[0];
    assert_eq!(
        rev.spec_number, "2.1",
        "the revision names the unchanged identity"
    );
    assert_eq!((rev.from_position, rev.to_position), (2, 1));
    assert_eq!(
        rev.at_unix, 1_700_000_000,
        "raw seconds, not a preformatted string"
    );
    assert!(moved.is_corrected());
}

#[test]
fn undo_and_redo_of_a_correction_leave_the_trail_identical() {
    // The trail must be exactly reversible. If redo re-added a second copy of the same
    // correction, N undo/redo cycles would fabricate N corrections and the audit trail
    // would become fiction.
    let mut p = RucdProject::new("test");
    p.messages = vec![msg("m1", "1"), msg("m2", "2"), msg("m3", "3")];
    // Message has no PartialEq, and it earns no derive just to satisfy one test:
    // compare the fields this feature is allowed to touch.
    let snapshot = |p: &RucdProject| -> Vec<(String, String, usize)> {
        p.messages
            .iter()
            .map(|m| {
                (
                    m.id.clone(),
                    m.sequence_number.clone(),
                    m.trace.revisions.len(),
                )
            })
            .collect()
    };
    let pristine = snapshot(&p);

    for _ in 0..5 {
        let rev = p
            .record_reorder("m2", 2, 3, 1_700_000_000)
            .expect("redo re-attaches the same revision");
        p.messages.swap(1, 2);
        assert!(
            p.remove_reorder("m2", &rev),
            "undo removes exactly that revision"
        );
        p.messages.swap(1, 2);
    }
    assert_eq!(
        snapshot(&p),
        pristine,
        "order and trail both return to the start"
    );
    assert!(
        p.messages.iter().all(|m| m.trace.revisions.is_empty()),
        "no correction survives its own undo"
    );
}

#[test]
fn duplicate_identities_are_counted_not_repaired() {
    // The tool reports a collision; it must not silently renumber, because the number
    // is a citation other documents depend on.
    let mut p = RucdProject::new("test");
    p.messages = vec![
        msg("m1", "4"),
        msg("m2", "4"),
        msg("m3", "4"),
        msg("m4", "5"),
    ];
    let c = p.trace_coverage();
    assert_eq!(
        c.duplicate_ids, 1,
        "one id is shared by more than one message"
    );
    assert_eq!(
        p.messages
            .iter()
            .map(|m| m.sequence_number.as_str())
            .collect::<Vec<_>>(),
        ["4", "4", "4", "5"],
        "duplicates stay exactly as typed"
    );
}

#[test]
fn coverage_counts_only_non_empty_fields() {
    let mut p = RucdProject::new("test");
    p.messages = vec![
        staged("m1", "1", "Interview", "Blueprint", "TC-1"),
        staged("m2", "2", "  ", "Blueprint", ""),
        msg("m3", "3"),
    ];
    let c = p.trace_coverage();
    assert_eq!(c.total, 3);
    assert_eq!(c.with_source, 1, "blank-padded source is not a source");
    assert_eq!(c.with_design_ref, 2);
    assert_eq!(c.with_test_ref, 1);
}

#[test]
fn elicited_id_is_recorded_once_and_never_overwritten() {
    // The original elicitation number is what lets an old citation still resolve, so
    // re-issuing a requirement keeps the ancestor. Nothing in the edit paths may
    // clobber it.
    let mut p = RucdProject::new("test");
    let mut m = msg("m1", "2.1");
    m.trace.elicited_id = "1".to_string();
    p.messages = vec![m];
    p.record_reorder("m1", 2, 1, 1_700_000_000).expect("record");
    assert_eq!(p.messages[0].trace.elicited_id, "1");
}

#[test]
fn a_no_op_move_records_nothing() {
    // Undo/redo plumbing calls this with from == to when a clamp makes the move a
    // no-op. Recording a revision there would manufacture corrections nobody made.
    let mut p = RucdProject::new("test");
    p.messages = vec![msg("m1", "1"), msg("m2", "2")];
    assert!(p.record_reorder("m1", 2, 2, 1_700_000_000).is_none());
    assert!(
        p.record_reorder("nope", 2, 1, 1_700_000_000).is_none(),
        "unknown id"
    );
    assert_eq!(p.trace_report().coverage.revision_count, 0);
}

#[test]
fn duplicate_positions_are_recorded_as_separate_corrections() {
    // The same requirement can legitimately move 3>1 twice. remove_reorder must take
    // the newest match, not whichever entry happens to sit last in the vector, or an
    // undo would delete the wrong history entry.
    let mut p = RucdProject::new("test");
    p.messages = vec![msg("m1", "1")];
    let first = p.record_reorder("m1", 3, 1, 1_000).unwrap();
    let second = p.record_reorder("m1", 3, 1, 2_000).unwrap();
    assert_eq!(p.messages[0].trace.revisions.len(), 2);
    assert!(p.remove_reorder("m1", &second));
    assert_eq!(
        p.messages[0].trace.revisions[0].at_unix, 1_000,
        "the older one stays"
    );
    assert!(p.remove_reorder("m1", &first));
    assert!(p.messages[0].trace.revisions.is_empty());
}

#[test]
fn next_step_names_the_one_thing_to_record() {
    // Every stage but the top must offer an action; a number with no next step is the
    // surface users switch off.
    assert_eq!(
        TraceStage::Unrecorded.next_step(),
        "record where this requirement came from"
    );
    assert_eq!(
        TraceStage::Sourced.next_step(),
        "record the design that satisfies it"
    );
    assert_eq!(
        TraceStage::Designed.next_step(),
        "record a test-case reference for it"
    );
    assert_eq!(TraceStage::Tested.next_step(), "all references recorded");
    assert_eq!(TraceStage::default(), TraceStage::Unrecorded);
    assert_eq!(TraceStage::MAX_NUMBER, 3);
}

#[test]
fn placeholder_text_buys_no_stage() {
    // The next-step field pre-fills the current value and invites the user to record a
    // reference, which is a direct invitation to type `TBD` to make the number go up.
    // Since the headline is a minimum, one stub row caps a diagram, and a paste of
    // `TBD` across every reference column would report a whole diagram as traced.
    for stub in [
        "TBD", "tbd", "TODO", "n/a", "N/A", "none", "-", "--", ".", "?", "  x  ",
    ] {
        let m = staged("m", "1", stub, stub, stub);
        assert_eq!(
            m.trace_stage(),
            TraceStage::Unrecorded,
            "{stub:?} is a placeholder and must not raise a stage"
        );
    }
    // A real pointer that merely happens to be short or mixed case still counts.
    assert_eq!(
        staged("m", "1", "Interview 2026-11-04", "BP-4.2", "TC-7").trace_stage(),
        TraceStage::Tested
    );
}

#[test]
fn coverage_and_stage_agree_on_placeholders() {
    // If coverage counted a placeholder as filled while staging ignored it, the report
    // could say "100% have a test reference" on a diagram where nothing reached Tested.
    let mut p = RucdProject::new("test");
    p.messages = vec![staged("m1", "1", "TBD", "TODO", "n/a")];
    let c = p.trace_coverage();
    assert_eq!(
        (c.with_source, c.with_design_ref, c.with_test_ref),
        (0, 0, 0)
    );
    assert_eq!(p.trace_report().stage, TraceStage::Unrecorded);

    p.messages = vec![staged("m1", "1", "Interview", "Blueprint 4.2", "TC-1")];
    let c = p.trace_coverage();
    assert_eq!(
        (c.with_source, c.with_design_ref, c.with_test_ref),
        (1, 1, 1)
    );
    assert_eq!(p.trace_report().stage, TraceStage::Tested);
}

#[test]
fn identity_defects_are_separated_by_kind() {
    // Three rows sharing one id is one collision but two untrustworthy rows, and a
    // blank id is an absent identity rather than a duplicate of another blank.
    let mut p = RucdProject::new("test");
    p.messages = vec![
        msg("m1", "4"),
        msg("m2", "4"),
        msg("m3", "4"),
        msg("m4", "5"),
    ];
    let c = p.trace_coverage();
    assert_eq!(c.duplicate_ids, 1, "one shared identifier");
    assert_eq!(c.surplus_rows, 2, "two rows have no valid identifier");
    assert_eq!(c.unnamed_requirements, 0);

    let mut p = RucdProject::new("test");
    p.messages = vec![msg("m1", ""), msg("m2", "   "), msg("m3", "7")];
    let c = p.trace_coverage();
    assert_eq!(c.unnamed_requirements, 2, "both blanks are unnamed rows");
    assert_eq!(c.duplicate_ids, 0, "and not a collision");
    assert_eq!(c.surplus_rows, 0);

    // A named blocker must render as something to open, never as an empty string.
    let r = p.trace_report();
    assert!(
        !r.blocking_requirement.is_empty(),
        "blocker name is never blank"
    );
    assert_eq!(r.blocking_requirement, "row 1 (no id)");
}

#[test]
fn derived_trace_is_written_but_never_trusted_on_load() {
    // The snapshot exists so a reader can see the matrix in the file. It is derived
    // data, so a file that carries a stale or impossible value for it must still open
    // and must come back with a report that matches its own messages.
    let dir = scratch_dir("stale-blob");
    let path = dir.join("stale");

    let mut p = RucdProject::new("stale");
    p.messages = vec![staged("m1", "1", "Interview", "Blueprint 4.2", "TC-1")];
    let written = save_project(&p, &path).expect("save");

    let raw = fs::read_to_string(&written).expect("read");
    assert!(
        raw.contains("\"derived_trace\""),
        "the matrix is written for readers"
    );
    assert!(
        raw.contains("\"test_ref\""),
        "and carries the recorded pointers"
    );

    // Hand-corrupt the blob: a stage spelling this build has never emitted, plus rows
    // that contradict the messages entirely.
    let corrupted = raw.replace("\"stage\": \"tested\"", "\"stage\": \"accepted\"");
    assert_ne!(corrupted, raw, "probe must actually mutate the blob");
    fs::write(&written, &corrupted).expect("write corrupted");

    let loaded = load_project(&written).expect("a stale derived blob must not block loading");
    assert_eq!(
        loaded.trace_report().stage,
        TraceStage::Tested,
        "rebuilt from messages"
    );
    assert_eq!(
        loaded.derived_trace.stage,
        TraceStage::Tested,
        "report matches the diagram"
    );
    assert_eq!(
        loaded.messages[0].trace.test_ref, "TC-1",
        "the record itself is untouched"
    );

    // An absent version must not lose the file either: nothing branches on it.
    let no_version = "{\"name\":\"x\",\"objects\":[],\"associations\":[],\"messages\":[]}";
    let vpath = dir.join("noversion");
    fs::write(&vpath, no_version).expect("write");
    let loaded = load_project(&vpath).expect("missing version is survivable");
    assert_eq!(loaded.name, "x");
    assert_eq!(loaded.version, rs_dma_lib::diagram::CURRENT_VERSION);

    // A file carrying nothing but a title should still open as an empty diagram.
    let bare = dir.join("bare");
    fs::write(&bare, "{\"name\":\"only-name\"}").expect("write bare");
    let loaded = load_project(&bare).expect("a minimal file opens as an empty diagram");
    assert!(loaded.objects.is_empty() && loaded.messages.is_empty());

    fs::remove_dir_all(&dir).ok();
}

#[test]
fn populated_trace_round_trips_field_for_field() {
    // The RTM columns are the deliverable. Anything dropped here is invisible in the
    // file and lost for anyone diffing two revisions.
    let dir = scratch_dir("trace-fields");
    let mut p = RucdProject::new("rtm");
    let mut m = staged(
        "m1",
        "2.1",
        "Interview 2026-11-04, AP-clerk",
        "Blueprint 4.2.1",
        "TC-FIN-AP-003-01",
    );
    m.trace.rationale = "Clerk needs to post an invoice without re-keying".into();
    m.trace.owner = "A. Okafor".into();
    m.trace.status = "In Progress".into();
    m.trace.elicited_id = "FIN-AP-003".into();
    m.trace.revisions.push(TraceRevision {
        spec_number: "2.1".into(),
        from_position: 3,
        to_position: 1,
        at_unix: 1_700_000_000,
    });
    p.messages = vec![m, msg("m2", "2.2")];

    let path = dir.join("rtm");
    let written = save_project(&p, &path).expect("save");
    assert_eq!(
        written,
        path.with_extension("rucd"),
        "save reports the real path"
    );
    let back = load_project(&written).expect("load");

    let a = &back.messages[0].trace;
    assert_eq!(a.source, "Interview 2026-11-04, AP-clerk");
    assert_eq!(a.design_ref, "Blueprint 4.2.1");
    assert_eq!(a.test_ref, "TC-FIN-AP-003-01");
    assert_eq!(
        a.rationale,
        "Clerk needs to post an invoice without re-keying"
    );
    assert_eq!(a.owner, "A. Okafor");
    assert_eq!(a.status, "In Progress");
    assert_eq!(a.elicited_id, "FIN-AP-003");
    assert_eq!(a.revisions.len(), 1, "the correction trail survives");
    assert_eq!(a.revisions[0].from_position, 3);
    assert_eq!(a.revisions[0].to_position, 1);
    assert_eq!(a.revisions[0].at_unix, 1_700_000_000);
    assert_eq!(
        back.messages[1].trace,
        Default::default(),
        "bare row stays bare"
    );
    assert_eq!(
        back.trace_report().stage,
        TraceStage::Unrecorded,
        "one untraced row caps the diagram"
    );

    // Saving twice must not drift: derived data recomputed from the same messages has
    // to produce byte-identical output.
    let path2 = dir.join("rtm2");
    save_project(&back, &path2).expect("re-save");
    let first = fs::read_to_string(&written).expect("read first");
    let again = fs::read_to_string(path2.with_extension("rucd")).expect("read second");
    // The two files differ only by the diagram name, so normalise it out before
    // comparing; everything else must be byte-identical.
    let first = first.replace("\"rtm\"", "\"\"");
    let again = again.replace("\"rtm2\"", "\"\"").replace("\"rtm\"", "\"\"");
    assert_eq!(first, again, "save/load/save is stable");

    fs::remove_dir_all(&dir).ok();
}

#[test]
fn a_citation_resolves_through_the_elicited_alias() {
    // The point of recording `elicited_id` is that a number quoted in an older
    // document still finds its row after a renumber. Without a resolver the alias is
    // decoration: present in the file, unusable by anyone holding the old citation.
    let mut p = RucdProject::new("test");
    let mut m1 = msg("m1", "4");
    m1.trace.elicited_id = "3".to_string();
    let m2 = msg("m2", "5");
    p.messages = vec![m1, m2];

    // Current identity resolves.
    assert_eq!(p.find_by_citation("4").map(|m| m.id.as_str()), Some("m1"));
    // Superseded identity resolves to the same row.
    assert_eq!(p.find_by_citation("3").map(|m| m.id.as_str()), Some("m1"));
    assert_eq!(
        p.find_by_citation(" 3 ").map(|m| m.id.as_str()),
        Some("m1"),
        "trim the citation"
    );
    // And nothing resolves to a row that merely contains the digits.
    assert_eq!(
        p.find_by_citation("").map(|m| m.id.as_str()),
        None,
        "empty cites nothing"
    );
    assert_eq!(p.find_by_citation("4.").map(|m| m.id.as_str()), None);
    assert_eq!(p.find_by_citation("5").map(|m| m.id.as_str()), Some("m2"));

    // Ambiguity is reported, not silently resolved to the first match. Here a row
    // still numbered 4 claims the alias "3", so two rows answer to "3": the renumbered
    // one and the one that never moved. That is the state in which no citation can be
    // trusted, and the report has to name it rather than pick a winner.
    let dup = msg("m3", "3");
    let mut same = p.clone();
    same.messages.push(dup);
    assert!(!same.citation_is_ambiguous("4"), "one row answers to 4");
    assert!(
        same.citation_is_ambiguous("3"),
        "m1 via its alias and m3 by number"
    );
    assert!(
        !p.citation_is_ambiguous("3"),
        "before the collision, 3 was unique"
    );
}

#[test]
fn alias_collisions_show_as_ambiguous_citations_not_duplicates() {
    // Every dotted number here is unique, so `duplicate_ids` is 0 and the diagram looks
    // clean. But m1 was elicited as 3 and later renumbered to 4, while m2 is live at 3:
    // a document citing "requirement 3" now has two candidates. The count that catches
    // this has to include superseded aliases, which is what `ambiguous_citations` is.
    let mut p = RucdProject::new("test");
    let mut m1 = msg("m1", "4");
    m1.trace.elicited_id = "3".to_string();
    p.messages = vec![m1, msg("m2", "3")];
    let c = p.trace_coverage();
    assert_eq!(c.duplicate_ids, 0, "no dotted id is duplicated");
    assert_eq!(c.surplus_rows, 0);
    assert_eq!(
        c.ambiguous_citations, 1,
        "but one citation reaches two rows"
    );
    assert!(p.citation_is_ambiguous("3"));

    // A row whose alias equals its own number is not a collision with anything.
    let mut quiet = RucdProject::new("test");
    let mut m = msg("m1", "4");
    m.trace.elicited_id = "4".to_string();
    quiet.messages = vec![m, msg("m2", "5")];
    assert_eq!(quiet.trace_coverage().ambiguous_citations, 0);
}
