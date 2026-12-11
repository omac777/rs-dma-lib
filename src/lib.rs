// rs-dma-lib/src/lib.rs
//
// Public API surface of the reusable DMA library.
// All data-model structs live in `diagram.rs`; this file re-exports
// them so existing consumers (rucd-editor, future CLI tools, etc.)
// can keep using `rs_dma_lib::ObjectInstantiation` and friends.

pub mod diagram;
pub mod history;
pub mod io;
pub mod layout;
pub mod rust_parser;

// Re-export every public item from diagram so the import path
// `rs_dma_lib::ObjectInstantiation` (and friends) still works.
pub use diagram::*;
