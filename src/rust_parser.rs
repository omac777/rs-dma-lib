// rs-dma-lib/src/rust_parser.rs
//
// Source-code ingestion: scans .rs files with `syn` and turns structs,
// traits, impl blocks, and enums into `RustType` definitions carrying
// basic attributes (RustField), basic services (RustService), and basic
// enumerations (RustEnum). Per David's complexity bound everything is
// names-and-type-strings only: no generics, lifetimes, discriminants,
// or visibility tracking.

use crate::{RustEnum, RustField, RustService, RustType};
use quote::quote;
use std::fs;
use std::path::Path;
use syn::{Item, ItemEnum, ItemImpl, ItemStruct, ItemTrait, parse_file, Type};

/// Ingests Rust source files from a directory and extracts types/traits
pub fn ingest_rust_sources(dir_path: &Path) -> Result<Vec<RustType>, String> {
    let mut types = Vec::new();

    for entry in walkdir::WalkDir::new(dir_path)
        .into_iter()
        .filter_map(|e| e.ok())
    {
        let path = entry.path();
        if path.extension().is_some_and(|ext| ext == "rs") {
            match ingest_single_file(path) {
                Ok(mut file_types) => types.append(&mut file_types),
                Err(e) => eprintln!("Warning: Failed to parse {:?}: {}", path, e),
            }
        }
    }

    Ok(types)
}

fn ingest_single_file(path: &Path) -> Result<Vec<RustType>, String> {
    let content = fs::read_to_string(path)
        .map_err(|e| format!("Failed to read file: {}", e))?;

    let file = parse_file(&content)
        .map_err(|e| format!("Failed to parse Rust file: {}", e))?;

    let mut types = Vec::new();
    let relative_path = path.to_string_lossy().to_string();

    // Collected during the pass, merged into matching structs afterwards:
    // impl-block methods keyed by target type name, and enums keyed by name.
    let mut impl_methods: Vec<(String, Vec<RustService>)> = Vec::new();
    let mut enums: Vec<RustEnum> = Vec::new();

    for item in file.items {
        match item {
            Item::Struct(struct_item) => {
                if let Some(rust_type) = extract_struct(&struct_item, &relative_path) {
                    types.push(rust_type);
                }
            }
            Item::Trait(trait_item) => {
                if let Some(rust_type) = extract_trait(&trait_item, &relative_path) {
                    types.push(rust_type);
                }
            }
            Item::Impl(impl_item) => {
                if let Some((target, services)) = extract_impl_services(&impl_item) {
                    impl_methods.push((target, services));
                }
            }
            Item::Enum(enum_item) => {
                enums.push(extract_enum(&enum_item));
            }
            _ => {}
        }
    }

    // Merge impl-block methods into the struct/trait with the same name.
    for (target, services) in impl_methods {
        if let Some(rust_type) = types.iter_mut().find(|t| t.name == target) {
            rust_type.services.extend(services);
        }
    }

    // Attach enums to the type with the same name; orphan enums are
    // kept as standalone RustType entries so nothing is silently lost.
    for rust_enum in enums {
        match types.iter_mut().find(|t| t.name == rust_enum.name) {
            Some(rust_type) => rust_type.enums.push(rust_enum),
            None => types.push(RustType {
                name: rust_enum.name.clone(),
                is_trait: false,
                fields: Vec::new(),
                services: Vec::new(),
                enums: vec![rust_enum],
                source_file: relative_path.clone(),
            }),
        }
    }

    Ok(types)
}

fn extract_struct(struct_item: &ItemStruct, source_file: &str) -> Option<RustType> {
    let name = struct_item.ident.to_string();
    let fields: Vec<RustField> = struct_item
        .fields
        .iter()
        .enumerate()
        .map(|(i, f)| {
            // Interpolate only the field's type, not the whole Field token
            // stream (which would include visibility and the name).
            let ty = &f.ty;
            RustField {
                name: f
                    .ident
                    .as_ref()
                    .map(|ident| ident.to_string())
                    .unwrap_or_else(|| format!("_{}", i)),
                ty: quote! { #ty }.to_string(),
            }
        })
        .collect();

    Some(RustType {
        name,
        is_trait: false,
        fields,
        services: Vec::new(), // Methods merged in from impl blocks
        enums: Vec::new(),
        source_file: source_file.to_string(),
    })
}

fn extract_trait(trait_item: &ItemTrait, source_file: &str) -> Option<RustType> {
    let name = trait_item.ident.to_string();
    let services: Vec<RustService> = trait_item
        .items
        .iter()
        .filter_map(|item| {
            if let syn::TraitItem::Fn(method) = item {
                Some(extract_signature(&method.sig))
            } else {
                None
            }
        })
        .collect();

    Some(RustType {
        name,
        is_trait: true,
        fields: Vec::new(),
        services,
        enums: Vec::new(),
        source_file: source_file.to_string(),
    })
}

/// Extracts `(target_type_name, services)` from an `impl` block.
/// Only plain `impl Foo` blocks are handled; `impl Trait for Foo`
/// and generic paths beyond the last segment are skipped as out of
/// David's "basic" bound.
fn extract_impl_services(impl_item: &ItemImpl) -> Option<(String, Vec<RustService>)> {
    let target = match impl_item.self_ty.as_ref() {
        Type::Path(type_path) => {
            let seg = type_path.path.segments.last()?;
            seg.ident.to_string()
        }
        _ => return None,
    };

    let services: Vec<RustService> = impl_item
        .items
        .iter()
        .filter_map(|item| {
            if let syn::ImplItem::Fn(method) = item {
                Some(extract_signature(&method.sig))
            } else {
                None
            }
        })
        .collect();

    Some((target, services))
}

/// Extracts a basic enumeration: variant names only.
/// Discriminants, generics, and attributes are deliberately ignored.
fn extract_enum(enum_item: &ItemEnum) -> RustEnum {
    RustEnum {
        name: enum_item.ident.to_string(),
        variants: enum_item
            .variants
            .iter()
            .map(|v| v.ident.to_string())
            .collect(),
    }
}

/// Builds a `RustService` from a function signature: parameter names
/// (best-effort idents) and a plain-string return type.
fn extract_signature(sig: &syn::Signature) -> RustService {
    let params: Vec<String> = sig
        .inputs
        .iter()
        .filter_map(|input| match input {
            syn::FnArg::Typed(pat_type) => match pat_type.pat.as_ref() {
                syn::Pat::Ident(ident) => Some(ident.ident.to_string()),
                _ => Some("_".to_string()),
            },
            syn::FnArg::Receiver(_) => None, // skip `self`
        })
        .collect();

    let return_ty = match &sig.output {
        syn::ReturnType::Default => String::new(),
        syn::ReturnType::Type(_, ty) => quote! { #ty }.to_string(),
    };

    RustService {
        name: sig.ident.to_string(),
        params,
        return_ty,
    }
}