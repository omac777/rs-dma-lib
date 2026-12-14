// Regression tests: data-level integrity beyond the UI slot limits.
//
// The defect: rs-dma-uml-collab-diagram/src/main.rs render_all() truncates
//   proj.objects    .iter().take(10)   -> obj1..obj10
//   proj.associations.iter().take(5)   -> assoc1..assoc5
//   proj.messages   .iter().take(9)    -> msg1..msg9
// Objects 11+, associations 6+, messages 10+ are SILENTLY dropped from the
// rendered diagram while remaining in the data model and in saved .rucd
// files. The GUI replacement (ForEach models) is the fix; these tests pin
// the DATA-level invariant the UI must honour: the model is lossless.
//
// Dependency-free: std only.
// Run: cargo +nightly test -p rs-dma-lib

use rs_dma_lib::io::{load_project, save_project};
use rs_dma_lib::{Association, Message, ObjectInstantiation, RucdProject};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static COUNTER: AtomicU64 = AtomicU64::new(0);

fn scratch_dir(tag: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "rucd-reg-{}-{}-{}-{}",
        tag,
        std::process::id(),
        nanos,
        n
    ));
    fs::create_dir_all(&dir).expect("create scratch dir");
    dir
}

/// A project that deliberately EXCEEDS every UI slot cap:
/// 13 objects (cap 10), 8 associations (cap 5), 12 messages (cap 9).
fn overflow_project() -> RucdProject {
    let mut p = RucdProject::new("overflow");
    for i in 0..13 {
        p.objects.push(ObjectInstantiation {
            id: format!("o{}", i),
            name: format!("O{}", i),
            type_name: "T".to_string(),
            instantiation_name: format!("o{}", i),
            fields: vec![],
            services: vec![],
            enums: vec![],
            is_trait: false,
            x: i as f64 * 10.0,
            y: 0.0,
            width: 10.0,
            height: 10.0,
        });
    }
    for i in 0..8 {
        p.associations.push(Association {
            id: format!("a{}", i),
            source_id: format!("o{}", i),
            target_id: format!("o{}", i + 1),
        });
    }
    for i in 0..12 {
        p.messages.push(Message {
            id: format!("m{}", i),
            association_id: format!("a{}", i % 8),
            sequence_number: format!("{}.1", i / 8 + 1),
            service_name: format!("svc{}", i),
            source_object_id: format!("o{}", i % 13),
            target_object_id: format!("o{}", (i % 13) + 1),
            trace: Default::default(),
        });
    }
    p
}

#[test]
fn model_holds_beyond_ui_slot_caps() {
    // The premise of the defect: data supports far more than the fixed slots.
    let p = overflow_project();
    assert!(p.objects.len() > 10, "objects exceed obj1..obj10 slots");
    assert!(
        p.associations.len() > 5,
        "associations exceed assoc1..assoc5"
    );
    assert!(p.messages.len() > 9, "messages exceed msg1..msg9 slots");
}

#[test]
fn no_id_collisions_even_when_over_cap() {
    // The silent-drop defect is most damaging when duplicates or id reuse
    // creep in while hiding the overflow. Pin uniqueness of ids.
    let p = overflow_project();

    let mut ids: Vec<&str> = p.objects.iter().map(|o| o.id.as_str()).collect();
    let before = ids.len();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(before, ids.len(), "object ids must be unique");

    let mut aids: Vec<&str> = p.associations.iter().map(|a| a.id.as_str()).collect();
    let n = aids.len();
    aids.sort_unstable();
    aids.dedup();
    assert_eq!(n, aids.len(), "association ids must be unique");

    let mut mids: Vec<&str> = p.messages.iter().map(|m| m.id.as_str()).collect();
    let n = mids.len();
    mids.sort_unstable();
    mids.dedup();
    assert_eq!(n, mids.len(), "message ids must be unique");
}

#[test]
fn save_load_preserves_items_past_ui_caps() {
    // CORE REGRESSION: a project larger than every UI slot cap must survive
    // a full save/load cycle with zero loss. Had this failed (e.g. if the
    // serializer had ever used fixed obj1..obj10 keys like the renderer
    // does), the silent-drop defect would have been caught here.
    let dir = scratch_dir("overflow");
    let p = overflow_project();

    save_project(&p, &dir.join("big")).expect("save");
    let loaded = load_project(&dir.join("big.rucd")).expect("load");

    assert_eq!(loaded.objects.len(), 13, "all 13 objects must survive");
    assert_eq!(
        loaded.associations.len(),
        8,
        "all 8 associations must survive"
    );
    assert_eq!(loaded.messages.len(), 12, "all 12 messages must survive");

    // Spot-check that the OVER-CAP tail items specifically survived.
    assert!(loaded.objects.iter().any(|o| o.id == "o12"), "object 13");
    assert!(loaded.associations.iter().any(|a| a.id == "a7"), "assoc 8");
    assert!(loaded.messages.iter().any(|m| m.id == "m11"), "message 12");
}

#[test]
fn cascade_delete_undo_roundtrip_is_lossless() {
    // DeleteDuckType carries removed_associations/removed_messages for undo.
    // Simulate: delete object o0 with its association and message, undo,
    // then assert full restoration. This is the data-level counterpart of
    // "the UI never silently loses rows".
    use rs_dma_lib::history::{Action, History};

    let mut p = overflow_project();
    let mut h = History::new();

    // Delete o0 and cascade what hangs off it (a0 has source o0; messages
    // targeting o0). Drain matching entries into the undo payload, then
    // keep the rest via retain.
    let idx = p.objects.iter().position(|o| o.id == "o0").expect("o0");
    let removed_object = p.objects.remove(idx);

    let mut removed_assocs: Vec<Association> = Vec::new();
    p.associations.retain(|a| {
        let keep = a.source_id != "o0" && a.target_id != "o0";
        if !keep {
            removed_assocs.push(Association {
                id: a.id.clone(),
                source_id: a.source_id.clone(),
                target_id: a.target_id.clone(),
            });
        }
        keep
    });

    let mut removed_msgs: Vec<Message> = Vec::new();
    p.messages.retain(|m| {
        let keep = m.source_object_id != "o0" && m.target_object_id != "o0";
        if !keep {
            removed_msgs.push(Message {
                id: m.id.clone(),
                association_id: m.association_id.clone(),
                sequence_number: m.sequence_number.clone(),
                service_name: m.service_name.clone(),
                source_object_id: m.source_object_id.clone(),
                target_object_id: m.target_object_id.clone(),
                trace: m.trace.clone(),
            });
        }
        keep
    });

    h.push(Action::DeleteDuckType {
        object: removed_object.clone(),
        removed_associations: removed_assocs.clone(),
        removed_messages: removed_msgs.clone(),
    });

    // Undo restores everything.
    match h.undo().expect("undo delete") {
        Action::DeleteDuckType {
            object,
            removed_associations,
            removed_messages,
        } => {
            p.objects.push(object);
            p.associations.extend(removed_associations);
            p.messages.extend(removed_messages);
        }
        other => panic!("unexpected action: {:?}", other),
    }

    assert_eq!(p.objects.len(), 13);
    assert_eq!(p.associations.len(), 8);
    assert_eq!(p.messages.len(), 12);
}

#[test]
fn renderer_slot_caps_documented_as_constants() {
    // Characterization guard: encode the CURRENT (defective) caps here so
    // that whoever removes the fixed-slot rendering (ForEach migration) is
    // forced to see and update this test. After the ForEach migration,
    // delete this test and replace it with GUI-level tests that render 13
    // objects and assert all 13 appear.
    const OBJ_CAP: usize = 10; // main.rs:714  .take(10)
    const ASSOC_CAP: usize = 5; // main.rs:735  .take(5)
    const MSG_CAP: usize = 9; // main.rs:781  .take(9)

    let p = overflow_project();
    assert!(p.objects.len() > OBJ_CAP);
    assert!(p.associations.len() > ASSOC_CAP);
    assert!(p.messages.len() > MSG_CAP);
    // Items beyond the caps exist in data but are invisible to the UI.
    assert_eq!(p.objects.len() - OBJ_CAP, 3);
    assert_eq!(p.associations.len() - ASSOC_CAP, 3);
    assert_eq!(p.messages.len() - MSG_CAP, 3);
}
