use crate::{RustType, RucdProject};
use quote::quote;
use std::fs;
use std::path::Path;
use syn::{Item, ItemStruct, ItemTrait, ItemImpl, parse_file};

/// Ingests Rust source files from a directory and extracts types/traits
pub fn ingest_rust_sources(dir_path: &Path) -> Result<Vec<RustType>, String> {
    let mut types = Vec::new();

    for entry in walkdir::WalkDir::new(dir_path)
        .into_iter()
        .filter_map(|e| e.ok())
    {
        let path = entry.path();
        if path.extension().map_or(false, |ext| ext == "rs") {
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
                types.extend(extract_impl_methods(&impl_item, &relative_path));
            }
            _ => {}
        }
    }

    Ok(types)
}

fn extract_struct(struct_item: &ItemStruct, source_file: &str) -> Option<RustType> {
    let name = struct_item.ident.to_string();
    let fields: Vec<String> = struct_item
        .fields
        .iter()
        .map(|f| {
            f.ident
                .as_ref()
                .map(|ident| format!("{}: {}", ident, quote! { #f.ty }))
                .unwrap_or_else(|| "unnamed".to_string())
        })
        .collect();

    Some(RustType {
        name,
        is_trait: false,
        methods: Vec::new(), // Methods will be added from impl blocks
        fields,
        source_file: source_file.to_string(),
    })
}

fn extract_trait(trait_item: &ItemTrait, source_file: &str) -> Option<RustType> {
    let name = trait_item.ident.to_string();
    let methods: Vec<String> = trait_item
        .items
        .iter()
        .filter_map(|item| {
            if let syn::TraitItem::Fn(method) = item {
                Some(method.sig.ident.to_string())
            } else {
                None
            }
        })
        .collect();

    Some(RustType {
        name,
        is_trait: true,
        methods,
        fields: Vec::new(),
        source_file: source_file.to_string(),
    })
}

fn extract_impl_methods(_impl_item: &ItemImpl, _source_file: &str) -> Vec<RustType> {
    // For impl blocks, we'll need to associate methods with existing types
    // This is a simplified version - full implementation would track type associations
    Vec::new()
}
