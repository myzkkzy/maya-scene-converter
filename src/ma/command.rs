//! Typed `.ma` commands produced by the parser.
//!
//! The parser keeps the file's order and meaning; it does not resolve node
//! names or apply `setAttr` to nodes. That is the node graph's job (#8).

/// An unquoted or quoted argument value.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Bare(String),
    Str(String),
}

impl Value {
    pub fn as_str(&self) -> &str {
        match self {
            Self::Bare(s) | Self::Str(s) => s,
        }
    }

    /// Numbers, and Maya's boolean words as 1 / 0.
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Self::Bare(s) => s.parse().ok().or_else(|| parse_bool(s).map(f64::from)),
            Self::Str(_) => None,
        }
    }

    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Self::Bare(s) => s.parse().ok(),
            Self::Str(_) => None,
        }
    }

    /// `yes`/`no`, `on`/`off`, `true`/`false`, `1`/`0`.
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Bare(s) => parse_bool(s),
            Self::Str(_) => None,
        }
    }
}

fn parse_bool(s: &str) -> Option<bool> {
    match s {
        "yes" | "on" | "true" | "1" => Some(true),
        "no" | "off" | "false" | "0" => Some(false),
        _ => None,
    }
}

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

/// Decoded `setAttr` values.
#[derive(Debug, Clone, PartialEq)]
pub enum AttrData {
    /// No `-type`: numbers and booleans, as written (may be empty).
    Values(Vec<Value>),
    /// `-type "string"`
    String(String),
    /// `-type "stringArray"`
    StringArray(Vec<String>),
    /// `-type "double2" / "float3" / "long2" / "short3" ...`: all components of
    /// one or more tuples, flattened.
    Tuple { ty: String, values: Vec<f64> },
    /// `-type "matrix"` with 16 values, row by row.
    Matrix([f64; 16]),
    /// `-type "doubleArray" / "floatArray" / "Int32Array" / "pointArray" /
    /// "vectorArray"`: the components, flattened (points have 4, vectors 3).
    NumericArray { ty: String, values: Vec<f64> },
    /// `-type "componentList"`: e.g. `["f[0:5]", "vtx[1]"]`.
    ComponentList(Vec<String>),
    /// Any other `-type` (`polyFaces`, `dataPolyComponent`, `matrix "xform"`,
    /// `nurbsCurve`, ...), decoded by the code that needs it.
    Raw { ty: String, values: Vec<Value> },
}
