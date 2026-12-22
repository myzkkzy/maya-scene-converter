//! Node graph mirroring the Maya dependency graph, and the DCC-independent
//! model built from it (ADR 0004).
//!
//! - [`attr`]: attribute values and paths (`.uvst[0].uvsp[0:13]`)
//! - [`graph`]: nodes, DAG hierarchy and connections
//! - [`mod@from_ma`]: builds the graph from a parsed `.ma` file
//! - [`references`]: reads the files a scene references
//! - [`model`]: the DCC-independent model built by `build/`

pub mod attr;
pub mod from_ma;
pub mod from_mb;
pub mod graph;
pub mod model;
pub mod references;

pub use attr::{AttrData, AttrPath, Index, Segment, Value};
pub use from_ma::{Built, from_ma, from_ma_file};
pub use from_mb::from_mb;
pub use graph::{
    AddedAttr, AttrEntry, Connection, FileReference, FindError, Node, NodeGraph, NodeId, Plug,
    SceneInfo,
};
