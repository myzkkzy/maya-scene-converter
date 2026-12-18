//! USD output written without OpenUSD (ADR 0002).
//!
//! [`layer`] holds the data, [`writer`] turns it into `.usda` text, and
//! [`name`] makes valid prim names. `usdz` packaging is #24.

pub mod layer;
pub mod name;
pub mod writer;

pub use layer::{
    Attribute, Layer, ListOp, Metadata, Prim, Property, Relationship, Specifier, Value, Variability,
};
pub use name::{NameRegistry, sanitize};
pub use writer::{to_usda, write_file};
