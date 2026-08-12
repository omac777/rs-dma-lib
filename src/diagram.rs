// rs-dma-lib/src/diagram.rs
//
// Source-of-truth data model for the RUCD collaboration diagram.
// All structs here are pure data — no Slint, no GUI, no I/O.
// Everything derives Serialize/Deserialize so we can round-trip
// through .json project files and (later) feed the SVG exporter.

use serde::{Deserialize, Serialize};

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

    /// Field names this duck-type holds, e.g. ["host", "port", "timeout"]
    #[serde(default)]
    pub fields: Vec<String>,

    /// Service (method) names this duck-type exposes,
    /// e.g. ["connect", "disconnect", "query"]
    #[serde(default)]
    pub services: Vec<String>,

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
/// `sequence_number` drives both the temporal ordering label ("1.1", "2.1")
/// and the vertical stacking offset so messages never overlap.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Message {
    pub id: String,
    pub association_id: String,
    pub sequence_number: String,
    pub service_name: String,
    pub source_object_id: String,
    pub target_object_id: String,
}

/// A Rust type or trait discovered by the source-code ingestion pass.
/// Kept for forward-compatibility with the "Ingest Rust" workflow.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RustType {
    pub name: String,
    pub is_trait: bool,
    pub methods: Vec<String>,
    pub fields: Vec<String>,
    pub source_file: String,
}

/// The entire .rucd project — the single serialisable unit that
/// gets saved to / loaded from a .json file.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RucdProject {
    pub name: String,
    pub version: String,
    pub objects: Vec<ObjectInstantiation>,
    pub associations: Vec<Association>,
    pub messages: Vec<Message>,
    pub ingested_types: Vec<RustType>,
}

impl RucdProject {
    pub fn new(name: &str) -> Self {
        Self {
            name: name.to_string(),
            version: "1.0".to_string(),
            objects: Vec::new(),
            associations: Vec::new(),
            messages: Vec::new(),
            ingested_types: Vec::new(),
        }
    }
}

/// Convenience alias so the rest of the codebase (and future docs)
/// can use David's preferred terminology.
pub type DuckType = ObjectInstantiation;
