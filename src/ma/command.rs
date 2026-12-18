//! Typed `.ma` commands produced by the parser.
//!
//! The parser keeps the file's order and meaning; it does not resolve node
//! names or apply `setAttr` to nodes; `scene::from_ma` does that.

pub use crate::scene::attr::{AttrData, Value};

/// A flag and its arguments as written, using the flag's short name
/// (e.g. `("na", [])`, `("ns", [Str("char")])`).
pub type Flag = (String, Vec<Value>);

/// One command and the line it starts on (1-based).
#[derive(Debug, Clone, PartialEq)]
pub struct Statement {
    pub line: u32,
    pub command: Command,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    /// `requires [-nodeType t]... [-dataType t]... "plugin" "version";`
    Requires {
        plugin: String,
        version: String,
        node_types: Vec<String>,
        data_types: Vec<String>,
    },
    /// `currentUnit -l centimeter -a degree -t film;`
    CurrentUnit {
        linear: Option<String>,
        angle: Option<String>,
        time: Option<String>,
    },
    /// `fileInfo "key" "value";`
    FileInfo { key: String, value: String },
    /// `file [-r] [-rdi n] [-ns ns] [-rfn node] ... "path";` (references, #26)
    File {
        path: String,
        /// `-r`: load as a reference (otherwise `-rdi` reference-depth info).
        reference: bool,
        flags: Vec<Flag>,
    },
    /// `createNode type [-n name] [-p parent] [-s] [-ss];`
    CreateNode {
        node_type: String,
        name: Option<String>,
        parent: Option<String>,
        /// `-s`: shared node such as `:time1`; reuse it if it exists.
        shared: bool,
    },
    /// `rename [-uid "UUID"] [old] [new];` With only `-uid`, it sets the UUID
    /// of the node created or selected last.
    Rename {
        uid: Option<String>,
        from: Option<String>,
        to: Option<String>,
    },
    /// `setAttr [flags] ".attr" [values];` on the node created or selected last
    /// (or on `node.attr` when the name contains a node).
    SetAttr(SetAttr),
    /// `addAttr -sn short -ln long -at type ...;` Flags are kept as written.
    AddAttr { flags: Vec<Flag> },
    /// `connectAttr "src.attr" "dst.attr" [-na] [-f] [-l on];`
    ConnectAttr {
        source: String,
        destination: String,
        next_available: bool,
        flags: Vec<Flag>,
    },
    /// `parent [-s] [-nc] [-r] [-a] [-add] "child"... "parent";`
    Parent {
        children: Vec<String>,
        /// `None` with `-w` (parent to the world).
        parent: Option<String>,
        flags: Vec<Flag>,
    },
    /// `select [-ne] [-add] name...;`
    Select {
        names: Vec<String>,
        flags: Vec<Flag>,
    },
    /// `relationship "kind" "node" "plug"...;` (light linking)
    Relationship { kind: String, args: Vec<String> },
}

/// `setAttr` with its data decoded by `-type`.
#[derive(Debug, Clone, PartialEq)]
pub struct SetAttr {
    /// Attribute path as written, e.g. `.uvst[0].uvsp[0:13]` or `node.v`.
    pub attr: String,
    /// `-s`: number of elements (for multi attributes and arrays).
    pub size: Option<usize>,
    /// `-k`, `-l`, `-cb`, `-ch`, `-av`, `-c` and other flags, except `-s` and `-type`.
    pub flags: Vec<Flag>,
    pub data: AttrData,
}
