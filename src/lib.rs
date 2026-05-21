use serde::{Deserialize, Serialize};

pub mod rust_parser;
pub mod io;

/// Represents a type or trait object instantiation in the diagram
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ObjectInstantiation {
    pub id: String,
    pub name: String,
    pub type_name: String,
    pub is_trait: bool,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// Represents an association between two object instantiations
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Association {
    pub id: String,
    pub source_id: String,
    pub target_id: String,
}

/// Represents a message (service/function call) in the diagram
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Message {
    pub id: String,
    pub association_id: String,
    pub sequence_number: String,
    pub service_name: String,
    pub source_object_id: String,
    pub target_object_id: String,
}

/// Represents an ingested Rust type/trait from source files
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RustType {
    pub name: String,
    pub is_trait: bool,
    pub methods: Vec<String>,
    pub fields: Vec<String>,
    pub source_file: String,
}

/// Represents the entire .rucd project file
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
