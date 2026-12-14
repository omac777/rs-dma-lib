// Integration tests for rs_dma_lib::history (undo/redo engine).
//
// Dependency-free: std only.
// Run: cargo +nightly test -p rs-dma-lib
//
// History is a pure stack engine: it stores Action values and returns them
// to the caller, which applies/inverts them against the project. These tests
// pin the stack semantics; a companion sketch below shows how the *same*
// apply/invert functions the GUI uses should be tested once extracted
// into the library (see report: duplicated match blocks in main.rs).

use rs_dma_lib::history::{Action, History};
use rs_dma_lib::{Association, Message, ObjectInstantiation};

fn obj(id: &str) -> ObjectInstantiation {
    ObjectInstantiation {
        id: id.to_string(),
        name: format!("{}: T", id),
        type_name: "T".to_string(),
        instantiation_name: id.to_string(),
        fields: vec![],
        services: vec![],
        enums: vec![],
        is_trait: false,
        x: 0.0,
        y: 0.0,
        width: 10.0,
        height: 10.0,
    }
}

fn assoc(id: &str) -> Association {
    Association {
        id: id.to_string(),
        source_id: "o1".to_string(),
        target_id: "o2".to_string(),
    }
}

fn msg(id: &str) -> Message {
    Message {
        id: id.to_string(),
        association_id: "a1".to_string(),
        sequence_number: "1.1".to_string(),
        service_name: "go".to_string(),
        source_object_id: "o1".to_string(),
        target_object_id: "o2".to_string(),
        trace: Default::default(),
    }
}

#[test]
fn fresh_history_has_nothing_to_undo_or_redo() {
    let mut h = History::new();
    assert!(!h.can_undo());
    assert!(!h.can_redo());
    assert!(h.undo().is_none());
    assert!(h.redo().is_none());
}

#[test]
fn undo_returns_actions_in_lifo_order() {
    let mut h = History::new();
    h.push(Action::CreateDuckType(obj("o1")));
    h.push(Action::CreateAssociation(assoc("a1")));
    h.push(Action::CreateMessage(msg("m1")));

    assert!(h.can_undo());
    assert!(!h.can_redo());

    // Must come out reverse insertion order.
    match h.undo().expect("undo 1") {
        Action::CreateMessage(m) => assert_eq!(m.id, "m1"),
        other => panic!("wrong action: {:?}", other),
    }
    match h.undo().expect("undo 2") {
        Action::CreateAssociation(a) => assert_eq!(a.id, "a1"),
        other => panic!("wrong action: {:?}", other),
    }
    match h.undo().expect("undo 3") {
        Action::CreateDuckType(o) => assert_eq!(o.id, "o1"),
        other => panic!("wrong action: {:?}", other),
    }
    assert!(!h.can_undo());
}

#[test]
fn redo_replays_in_forward_order() {
    let mut h = History::new();
    h.push(Action::CreateDuckType(obj("o1")));
    h.push(Action::CreateDuckType(obj("o2")));

    // Undo both so the redo stack holds the full undone sequence.
    h.undo().expect("undo o2");
    h.undo().expect("undo o1");
    assert!(h.can_redo());

    // Redo replays in forward (insertion) order: o1 then o2.
    match h.redo().expect("redo o1") {
        Action::CreateDuckType(o) => assert_eq!(o.id, "o1", "redo replays oldest-undone first"),
        other => panic!("wrong action: {:?}", other),
    }
    match h.redo().expect("redo o2") {
        Action::CreateDuckType(o) => assert_eq!(o.id, "o2"),
        other => panic!("wrong action: {:?}", other),
    }
    assert!(!h.can_redo());
    assert!(h.redo().is_none(), "redo stack must be drained");
}

#[test]
fn push_after_undo_clears_redo_stack() {
    // The classic branching rule: doing a new action invalidates redo.
    let mut h = History::new();
    h.push(Action::CreateDuckType(obj("o1")));
    h.push(Action::CreateDuckType(obj("o2")));
    h.undo().expect("undo");
    assert!(h.can_redo());

    h.push(Action::CreateAssociation(assoc("a1")));
    assert!(!h.can_redo(), "push must clear the redo stack (branching)");
    assert!(h.undo().is_some()); // a1
    assert!(h.undo().is_some()); // o1
    assert!(!h.can_undo());
}

#[test]
fn undo_redo_cycle_is_identity() {
    let mut h = History::new();
    let moves: Vec<Action> = vec![
        Action::CreateDuckType(obj("o1")),
        Action::MoveDuckType {
            id: "o1".to_string(),
            old_x: 0.0,
            old_y: 0.0,
            new_x: 100.0,
            new_y: 50.0,
        },
        Action::UpdateMessage {
            id: "m1".to_string(),
            old_message: Box::new(msg("m1")),
            new_message: Box::new(msg("m2")),
        },
    ];
    for a in moves.clone() {
        h.push(a);
    }

    // Undo everything, then redo everything: stack must be back to full.
    for _ in 0..3 {
        h.undo().expect("undo");
    }
    assert!(!h.can_undo());
    for (i, expected) in moves.iter().enumerate() {
        let got = h.redo().unwrap_or_else(|| panic!("redo {}", i));
        assert!(action_shape_eq(expected, &got), "redo #{} mismatch", i);
    }
    assert!(!h.can_redo());
}

#[test]
fn clear_drops_both_stacks() {
    let mut h = History::new();
    h.push(Action::CreateDuckType(obj("o1")));
    h.push(Action::CreateDuckType(obj("o2")));
    h.undo().expect("undo");
    assert!(h.can_undo() && h.can_redo());

    h.clear(); // e.g. on project load
    assert!(!h.can_undo());
    assert!(!h.can_redo());
}

#[test]
fn delete_action_carries_cascade_payload() {
    // DeleteDuckType must carry the removed associations and messages so
    // undo can restore them. Pin that the payload survives the clone().
    let mut h = History::new();
    h.push(Action::DeleteDuckType {
        object: obj("o1"),
        removed_associations: vec![assoc("a1"), assoc("a2")],
        removed_messages: vec![msg("m1")],
    });

    let a = h.undo().expect("undo");
    match a {
        Action::DeleteDuckType {
            object,
            removed_associations,
            removed_messages,
        } => {
            assert_eq!(object.id, "o1");
            assert_eq!(removed_associations.len(), 2, "cascade payload preserved");
            assert_eq!(removed_messages.len(), 1);
        }
        other => panic!("wrong action: {:?}", other),
    }
}

// --- Sketch for the companion library API (recommended extraction) --------
//
// The GUI currently duplicates apply/invert logic (main.rs ~line 96 and
// ~line 158). Recommended: move these into rs-dma-lib as
//
//     pub fn apply_action(proj: &mut RucdProject, action: &Action)
//     pub fn invert_action(proj: &mut RucdProject, action: &Action)
//
// and test the real invariants:
//
// #[test]
// fn apply_then_invert_restores_project() {
//     let mut proj = RucdProject::new("t");
//     let action = Action::CreateDuckType(obj("o1"));
//     apply_action(&mut proj, &action);
//     assert_eq!(proj.objects.len(), 1);
//     invert_action(&mut proj, &action);
//     assert!(proj.objects.is_empty());
// }
//
// #[test]
// fn delete_duck_type_invert_restores_cascade() {
//     let mut proj = RucdProject::new("t");
//     proj.objects.push(obj("o1"));
//     proj.associations.push(assoc("a1"));
//     let action = Action::DeleteDuckType {
//         object: proj.objects.remove(0),
//         removed_associations: proj.associations.drain(..).collect(),
//         removed_messages: vec![],
//     };
//     assert!(proj.objects.is_empty() && proj.associations.is_empty());
//     invert_action(&mut proj, &action);
//     assert_eq!(proj.objects.len(), 1);
//     assert_eq!(proj.associations.len(), 1);
// }
//
// These sketches compile only after the lib exposes apply/invert; keep them
// commented (or #[ignore]) until then so the gate stays green.

/// Structural comparison of two Action values (Action has no PartialEq).
fn action_shape_eq(a: &Action, b: &Action) -> bool {
    match (a, b) {
        (Action::CreateDuckType(x), Action::CreateDuckType(y)) => x.id == y.id,
        (Action::CreateAssociation(x), Action::CreateAssociation(y)) => x.id == y.id,
        (Action::CreateMessage(x), Action::CreateMessage(y)) => x.id == y.id,
        (
            Action::MoveDuckType {
                id: xi,
                new_x: x1,
                new_y: y1,
                ..
            },
            Action::MoveDuckType {
                id: yi,
                new_x: x2,
                new_y: y2,
                ..
            },
        ) => xi == yi && *x1 == *x2 && *y1 == *y2,
        (Action::UpdateDuckType { id: xi, .. }, Action::UpdateDuckType { id: yi, .. }) => xi == yi,
        (Action::UpdateMessage { id: xi, .. }, Action::UpdateMessage { id: yi, .. }) => xi == yi,
        _ => false,
    }
}
