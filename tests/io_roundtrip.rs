// Integration tests for rs_dma_lib::io (save/load round-trip).
//
// Dependency-free: std only (no tempfile, no assert_eq macros beyond std).
// Run: cargo +nightly test -p rs-dma-lib
//
// These tests pin the .rucd JSON contract so that when the data model gains
// type-internals fields (attributes/services/enums), old files still load
// and new fields survive a round-trip.

use rs_dma_lib::io::{load_project, save_project};
use rs_dma_lib::{
    Association, Message, ObjectInstantiation, RucdProject, RustEnum, RustField, RustService,
    RustType,
};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static COUNTER: AtomicU64 = AtomicU64::new(0);

/// Unique scratch dir per test. std-only substitute for the tempfile crate.
fn scratch_dir(tag: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "rucd-io-test-{}-{}-{}-{}",
        tag,
        std::process::id(),
        nanos,
        n
    ));
    fs::create_dir_all(&dir).expect("create scratch dir");
    dir
}

fn sample_object(id: &str, name: &str, type_name: &str) -> ObjectInstantiation {
    ObjectInstantiation {
        id: id.to_string(),
        name: name.to_string(),
        type_name: type_name.to_string(),
        instantiation_name: id.to_string(),
        fields: vec![
            RustField {
                name: "host".into(),
                ty: "String".into(),
            },
            RustField::named("port"),
        ],
        services: vec![RustService {
            name: "connect".into(),
            params: vec!["host".into()],
            return_ty: "bool".into(),
        }],
        enums: vec![RustEnum {
            name: "State".into(),
            variants: vec!["Open".into(), "Closed".into()],
        }],
        is_trait: false,
        x: 80.0,
        y: 120.5,
        width: 140.0,
        height: 60.0,
    }
}

fn sample_project() -> RucdProject {
    let mut p = RucdProject::new("demo");
    p.objects.push(sample_object("o1", "A: App", "App"));
    p.objects.push(sample_object("o2", "B: Db", "Db"));
    p.associations.push(Association {
        id: "a1".to_string(),
        source_id: "o1".to_string(),
        target_id: "o2".to_string(),
    });
    p.messages.push(Message {
        id: "m1".to_string(),
        association_id: "a1".to_string(),
        sequence_number: "1.1".to_string(),
        service_name: "connect".to_string(),
        source_object_id: "o1".to_string(),
        target_object_id: "o2".to_string(),
        trace: Default::default(),
    });
    p.ingested_types.push(RustType {
        name: "App".to_string(),
        is_trait: false,
        fields: vec![RustField {
            name: "host".into(),
            ty: "String".into(),
        }],
        services: vec![RustService::named("run")],
        enums: vec![],
        source_file: "src/app.rs".to_string(),
    });
    p
}

/// Field-by-field equality (RucdProject does not derive PartialEq).
fn assert_project_eq(a: &RucdProject, b: &RucdProject) {
    assert_eq!(a.name, b.name, "project name");
    assert_eq!(a.version, b.version, "project version");
    assert_eq!(a.objects.len(), b.objects.len(), "object count");
    for (x, y) in a.objects.iter().zip(&b.objects) {
        assert_eq!(x.id, y.id);
        assert_eq!(x.name, y.name);
        assert_eq!(x.type_name, y.type_name);
        assert_eq!(x.instantiation_name, y.instantiation_name);
        assert_eq!(x.fields, y.fields);
        assert_eq!(x.services, y.services);
        assert_eq!(x.enums, y.enums);
        assert_eq!(x.is_trait, y.is_trait);
        // f64 geometry must round-trip bit-exact through serde_json.
        assert_eq!(x.x, y.x);
        assert_eq!(x.y, y.y);
        assert_eq!(x.width, y.width);
        assert_eq!(x.height, y.height);
    }
    assert_eq!(a.associations.len(), b.associations.len());
    for (x, y) in a.associations.iter().zip(&b.associations) {
        assert_eq!(x.id, y.id);
        assert_eq!(x.source_id, y.source_id);
        assert_eq!(x.target_id, y.target_id);
    }
    assert_eq!(a.messages.len(), b.messages.len());
    for (x, y) in a.messages.iter().zip(&b.messages) {
        assert_eq!(x.id, y.id);
        assert_eq!(x.association_id, y.association_id);
        assert_eq!(x.sequence_number, y.sequence_number);
        assert_eq!(x.service_name, y.service_name);
        assert_eq!(x.source_object_id, y.source_object_id);
        assert_eq!(x.target_object_id, y.target_object_id);
        // The whole RTM record must survive, including the correction trail and the
        // elicited id: these are the fields an auditor reads out of the file.
        assert_eq!(x.trace, y.trace, "traceability record for {}", x.id);
    }
    assert_eq!(a.ingested_types.len(), b.ingested_types.len());
    for (x, y) in a.ingested_types.iter().zip(&b.ingested_types) {
        assert_eq!(x.name, y.name);
        assert_eq!(x.is_trait, y.is_trait);
        assert_eq!(x.services, y.services);
        assert_eq!(x.fields, y.fields);
        assert_eq!(x.enums, y.enums);
        assert_eq!(x.source_file, y.source_file);
    }
}

#[test]
fn roundtrip_preserves_every_field() {
    let dir = scratch_dir("roundtrip");
    let path = dir.join("proj");
    let project = sample_project();

    save_project(&project, &path).expect("save");
    // save_project coerces the extension to .rucd ...
    let loaded = load_project(&dir.join("proj.rucd")).expect("load");
    assert_project_eq(&project, &loaded);
}

#[test]
fn double_roundtrip_is_byte_stable() {
    // Save -> load -> save must produce identical JSON bytes. Guards the
    // serializer against order/format drift between editor sessions.
    let dir = scratch_dir("stable");
    let project = sample_project();

    save_project(&project, &dir.join("first")).expect("save first");
    let reloaded = load_project(&dir.join("first.rucd")).expect("load first");
    save_project(&reloaded, &dir.join("second")).expect("save second");

    let a = fs::read_to_string(dir.join("first.rucd")).expect("read first");
    let b = fs::read_to_string(dir.join("second.rucd")).expect("read second");
    assert_eq!(a, b, "re-serialized JSON must be byte-identical");
}

#[test]
fn save_coerces_extension_to_rucd() {
    let dir = scratch_dir("ext");
    let project = sample_project();

    save_project(&project, &dir.join("proj")).expect("save");
    assert!(dir.join("proj.rucd").exists(), "expected proj.rucd");
    assert!(!dir.join("proj").exists(), "bare path must not be written");
}

#[test]
fn save_does_not_double_extension() {
    let dir = scratch_dir("ext2");
    let project = sample_project();

    save_project(&project, &dir.join("proj.rucd")).expect("save");
    assert!(dir.join("proj.rucd").exists());
    assert!(
        !dir.join("proj.rucd.rucd").exists(),
        "extension must not be appended twice"
    );
}

#[test]
fn load_applies_serde_defaults_for_missing_optional_keys() {
    // A file written by an older version without instantiation_name /
    // fields / services / is_trait must still load with defaults.
    // When type-internals fields are added, they MUST get #[serde(default)]
    // for the same reason; extend this fixture accordingly.
    let dir = scratch_dir("defaults");
    let legacy_json = r#"{
        "name": "old",
        "version": "0.9",
        "objects": [
            {"id":"o1","name":"A","type_name":"App","x":0.0,"y":0.0,"width":1.0,"height":1.0}
        ],
        "associations": [],
        "messages": [],
        "ingested_types": []
    }"#;
    fs::write(dir.join("legacy.rucd"), legacy_json).expect("write legacy");

    let p = load_project(&dir.join("legacy.rucd")).expect("load legacy");
    assert_eq!(p.objects.len(), 1);
    let o = &p.objects[0];
    assert_eq!(o.instantiation_name, "", "missing key -> default");
    assert!(o.fields.is_empty(), "missing key -> default");
    assert!(o.services.is_empty(), "missing key -> default");
    assert!(o.enums.is_empty(), "missing key -> default");
    assert!(!o.is_trait, "missing key -> default");
}

#[test]
fn load_tolerates_unknown_future_fields() {
    // Forward-compat probe: files from a FUTURE version carrying unknown
    // keys (e.g. the planned type-internals) must still load on this build.
    // This holds only because RucdProject lacks #[serde(deny_unknown_fields)];
    // if that attribute is ever added, this test fails loudly (intended).
    let dir = scratch_dir("future");
    let future_json = r#"{
        "name": "future",
        "version": "2.0",
        "objects": [
            {"id":"o1","name":"A","type_name":"App","x":0.0,"y":0.0,"width":1.0,"height":1.0,
             "type_internals":{"attributes":[{"name":"host","ty":"String"}],"enums":[]}}
        ],
        "associations": [],
        "messages": [],
        "ingested_types": [],
        "some_new_project_level_field": 42
    }"#;
    fs::write(dir.join("future.rucd"), future_json).expect("write future");

    let p = load_project(&dir.join("future.rucd")).expect("load future file");
    assert_eq!(p.name, "future");
    assert_eq!(p.objects.len(), 1);
}

#[test]
fn load_rejects_garbage() {
    let dir = scratch_dir("garbage");
    fs::write(dir.join("bad.rucd"), "this is not json {{{").expect("write");
    let err = load_project(&dir.join("bad.rucd")).expect_err("must fail");
    assert!(err.contains("Failed to parse"), "error message: {}", err);
}

#[test]
fn load_missing_file_is_error_not_panic() {
    let dir = scratch_dir("missing");
    let err = load_project(&dir.join("nope.rucd")).expect_err("must fail");
    assert!(err.contains("Failed to read"), "error message: {}", err);
}

#[test]
fn unicode_and_special_chars_roundtrip() {
    let dir = scratch_dir("unicode");
    let mut p = RucdProject::new("缓存 🦀 \"quoted\" \\back");
    p.objects.push(ObjectInstantiation {
        id: "o1".into(),
        name: "A: 缓存".into(),
        type_name: "App".into(),
        instantiation_name: "ä½ ".into(),
        fields: vec![RustField {
            name: "naïve: String".into(),
            ty: "".into(),
        }],
        services: vec![RustService::named("ünïcø∂ë")],
        enums: vec![],
        is_trait: true,
        x: -0.000_1,
        y: 1e10,
        width: 0.0,
        height: f64::MIN_POSITIVE,
    });

    save_project(&p, &dir.join("uni")).expect("save");
    let loaded = load_project(&dir.join("uni.rucd")).expect("load");
    assert_project_eq(&p, &loaded);
}
