// Integration tests for rs_dma_lib::rust_parser (source ingestion).
//
// Tests the ACTUAL current syntax support of ingest_rust_sources:
//   - structs  -> RustType.fields (RustField{name, ty})
//   - traits   -> RustType.services (RustService{name, params, return_ty}), is_trait
//   - impl Foo -> services merged onto the struct named Foo (same file)
//   - enums    -> RustType.enums (RustEnum{name, variants}); attached to a
//                 same-named type or kept as a standalone entry
//
// Known gaps these tests pin (so future changes are deliberate, not silent):
//   - impl blocks in a DIFFERENT file than the struct do not merge
//     (merging is per-file, keyed by name only)
//   - `impl Trait for Foo` blocks attach nothing (target is `Foo`, so they
//     merge onto Foo if present; a trait-only impl for a foreign type is dropped)
//   - enum discriminants and generics are ignored by design (David's bound)
//
// Dependency-free: std only.
// Run: cargo +nightly test -p rs-dma-lib

use rs_dma_lib::rust_parser::ingest_rust_sources;
use std::fs;
use std::path::{Path, PathBuf};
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
        "rucd-parser-{}-{}-{}-{}",
        tag,
        std::process::id(),
        nanos,
        n
    ));
    fs::create_dir_all(&dir).expect("create scratch dir");
    dir
}

fn write_src(dir: &Path, name: &str, content: &str) {
    fs::write(dir.join(name), content).expect("write source");
}

fn find<'a>(types: &'a [rs_dma_lib::RustType], name: &str) -> Option<&'a rs_dma_lib::RustType> {
    types.iter().find(|t| t.name == name)
}

#[test]
fn struct_fields_become_typed_rustfields() {
    let dir = scratch_dir("struct");
    write_src(
        &dir,
        "app.rs",
        r#"
        pub struct App {
            pub host: String,
            port: u16,
        }
        "#,
    );

    let types = ingest_rust_sources(&dir).expect("ingest");
    let app = find(&types, "App").expect("App ingested");
    assert!(!app.is_trait);
    assert_eq!(app.fields.len(), 2);
    assert_eq!(app.fields[0].name, "host");
    // quote! renders "String" for a bare path; exact spacing is an
    // implementation detail, so compare trimmed.
    assert_eq!(app.fields[0].ty.trim(), "String");
    assert_eq!(app.fields[1].name, "port");
    assert_eq!(app.fields[1].ty.trim(), "u16");
    assert!(app.services.is_empty());
    assert!(app.enums.is_empty());
}

#[test]
fn tuple_struct_fields_get_synthetic_names() {
    let dir = scratch_dir("tuple");
    write_src(&dir, "pair.rs", "struct Pair(u32, String);");

    let types = ingest_rust_sources(&dir).expect("ingest");
    let pair = find(&types, "Pair").expect("Pair ingested");
    assert_eq!(pair.fields.len(), 2);
    // extract_struct names missing idents "_0", "_1".
    assert_eq!(pair.fields[0].name, "_0");
    assert_eq!(pair.fields[1].name, "_1");
}

#[test]
fn trait_methods_become_services() {
    let dir = scratch_dir("trait");
    write_src(
        &dir,
        "store.rs",
        r#"
        trait Store {
            fn connect(&self, host: &str) -> bool;
            fn query(&self, sql: String);
            // associated const is not a service
            const VERSION: u32 = 1;
        }
        "#,
    );

    let types = ingest_rust_sources(&dir).expect("ingest");
    let store = find(&types, "Store").expect("Store ingested");
    assert!(store.is_trait, "traits must be flagged is_trait");
    assert_eq!(store.services.len(), 2, "const is not a service");

    let connect = store.services.iter().find(|s| s.name == "connect").expect("connect");
    assert_eq!(connect.params, vec!["host".to_string()], "self is skipped");
    assert_eq!(connect.return_ty.trim(), "bool");

    let query = store.services.iter().find(|s| s.name == "query").expect("query");
    assert!(query.return_ty.is_empty(), "void return is empty string");
    assert!(store.fields.is_empty());
}

#[test]
fn impl_block_services_merge_into_same_file_struct() {
    let dir = scratch_dir("impl");
    write_src(
        &dir,
        "cache.rs",
        r#"
        struct Cache {
            entries: u32,
        }

        impl Cache {
            fn get(&self, key: String) -> bool { true }
            fn put(&self, key: String, value: String) {}
        }
        "#,
    );

    let types = ingest_rust_sources(&dir).expect("ingest");
    let cache = find(&types, "Cache").expect("Cache ingested");
    assert_eq!(cache.fields.len(), 1);
    assert_eq!(cache.services.len(), 2, "impl methods merge by type name");
    assert!(cache.services.iter().any(|s| s.name == "get"));
    let put = cache.services.iter().find(|s| s.name == "put").expect("put");
    assert_eq!(put.params, vec!["key".to_string(), "value".to_string()]);
    assert!(put.return_ty.is_empty());
}

#[test]
fn impl_for_trait_still_merges_by_target_name() {
    // extract_impl_services keys on the LAST path segment of self_ty,
    // so `impl Store for Cache` merges onto Cache (not Store). Pin the
    // behavior; if the design changes, this test says so explicitly.
    let dir = scratch_dir("impltrait");
    write_src(
        &dir,
        "cache.rs",
        r#"
        struct Cache;
        impl Store for Cache {
            fn save(&self) -> bool { true }
        }
        "#,
    );

    let types = ingest_rust_sources(&dir).expect("ingest");
    let cache = find(&types, "Cache").expect("Cache");
    assert_eq!(cache.services.len(), 1, "impl-for merges onto target type");
    assert_eq!(cache.services[0].name, "save");
}

#[test]
fn impl_in_different_file_is_silently_unmerged() {
    // KNOWN LIMITATION (pinned): merging is per-file. A struct in a.rs and
    // its impl in b.rs never combine: the struct keeps zero services, and
    // the impl block itself emits no RustType (extract_impl_services only
    // merges, never creates entries), so its methods vanish silently.
    // If cross-file merging is implemented, update this test deliberately.
    let dir = scratch_dir("crossfile");
    write_src(&dir, "a.rs", "struct Widget;");
    write_src(&dir, "b.rs", "impl Widget { fn spin(&self) {} }");

    let types = ingest_rust_sources(&dir).expect("ingest");
    let widget_entries: Vec<_> = types.iter().filter(|t| t.name == "Widget").collect();
    assert_eq!(
        widget_entries.len(),
        1,
        "only the struct entry exists; the impl in b.rs emits nothing"
    );
    assert_eq!(
        widget_entries[0].services.len(),
        0,
        "methods in a foreign file are silently unmerged"
    );
}

#[test]
fn enum_variants_are_extracted() {
    let dir = scratch_dir("enum");
    write_src(
        &dir,
        "state.rs",
        r#"
        enum State {
            Open,
            Closed,
            Error(u32),
        }
        "#,
    );

    let types = ingest_rust_sources(&dir).expect("ingest");
    let state = find(&types, "State").expect("State ingested");
    // Orphan enums become standalone entries (nothing silently lost).
    assert_eq!(state.enums.len(), 1);
    assert_eq!(state.enums[0].name, "State");
    assert_eq!(
        state.enums[0].variants,
        vec!["Open".to_string(), "Closed".to_string(), "Error".to_string()]
    );
    assert!(state.fields.is_empty());
    assert!(state.services.is_empty());
}

#[test]
fn enum_with_discriminants_keeps_names_only() {
    // David's bound: names only, discriminants deliberately ignored.
    let dir = scratch_dir("enumdisc");
    write_src(
        &dir,
        "level.rs",
        r#"
        enum Level { Low = 1, High = 10 }
        "#,
    );

    let types = ingest_rust_sources(&dir).expect("ingest");
    let level = find(&types, "Level").expect("Level ingested");
    assert_eq!(level.enums[0].variants, vec!["Low".to_string(), "High".to_string()]);
}

#[test]
fn enum_is_not_silently_dropped() {
    // Regression for the OLD parser, which had no Item::Enum arm at all:
    // enums vanished without a trace. This test would have caught that.
    let dir = scratch_dir("enumdrop");
    write_src(&dir, "e.rs", "enum Color { Red, Green, Blue }");

    let types = ingest_rust_sources(&dir).expect("ingest");
    assert!(
        !types.is_empty(),
        "an enum-only file must yield a type entry (old parser: silent drop)"
    );
    let color = find(&types, "Color").expect("Color present");
    assert_eq!(color.enums[0].variants.len(), 3);
}

#[test]
fn non_rs_files_and_parse_errors_are_tolerated() {
    // ingest_rust_sources warns and continues on bad files, returns Ok.
    let dir = scratch_dir("mixed");
    write_src(&dir, "good.rs", "struct Good;");
    write_src(&dir, "bad.rs", "fn broken( {{{");
    write_src(&dir, "readme.txt", "struct NotRust;");

    let types = ingest_rust_sources(&dir).expect("ok despite bad file");
    assert!(find(&types, "Good").is_some());
    assert!(find(&types, "NotRust").is_none(), ".txt is never ingested");
    assert!(find(&types, "broken").is_none());
}

#[test]
fn empty_dir_yields_empty_vec_not_error() {
    let dir = scratch_dir("empty");
    let types = ingest_rust_sources(&dir).expect("empty dir is ok");
    assert!(types.is_empty());
}