//! In-memory USD layer: the data the [`writer`](super::writer) turns into
//! `.usda` text.
//!
//! This is a small subset of the USD data model, enough for meshes,
//! materials, UsdSkel and baked animation. It knows nothing about Maya.

/// A whole `.usda` file.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Layer {
    /// `doc` layer metadata.
    pub doc: Option<String>,
    /// Name of a root prim (not a path), e.g. `"Root"`.
    pub default_prim: Option<String>,
    /// `"Y"` or `"Z"`.
    pub up_axis: Option<String>,
    pub meters_per_unit: Option<f64>,
    pub time_codes_per_second: Option<f64>,
    pub frames_per_second: Option<f64>,
    pub start_time_code: Option<f64>,
    pub end_time_code: Option<f64>,
    pub root_prims: Vec<Prim>,
}

/// `def`, `over` or `class`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Specifier {
    #[default]
    Def,
    Over,
    Class,
}

impl Specifier {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Def => "def",
            Self::Over => "over",
            Self::Class => "class",
        }
    }
}

/// A prim and its subtree.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Prim {
    pub specifier: Specifier,
    /// Schema type such as `Xform` or `Mesh`; `None` for a typeless prim.
    pub type_name: Option<String>,
    /// A valid USD identifier (see [`super::name`]).
    pub name: String,
    pub metadata: Vec<Metadata>,
    pub properties: Vec<Property>,
    pub children: Vec<Prim>,
}

impl Prim {
    /// `def <type_name> "<name>"`.
    pub fn new(type_name: &str, name: impl Into<String>) -> Self {
        Self {
            type_name: Some(type_name.to_string()),
            name: name.into(),
            ..Self::default()
        }
    }

    pub fn with_metadata(mut self, metadata: Metadata) -> Self {
        self.metadata.push(metadata);
        self
    }

    pub fn with_attribute(mut self, attribute: Attribute) -> Self {
        self.properties.push(Property::Attribute(attribute));
        self
    }

    pub fn with_relationship(mut self, relationship: Relationship) -> Self {
        self.properties.push(Property::Relationship(relationship));
        self
    }

    pub fn with_child(mut self, child: Prim) -> Self {
        self.children.push(child);
        self
    }
}

/// A list-op metadata operation (`prepend apiSchemas = [...]`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListOp {
    Prepend,
    Append,
    Delete,
}

impl ListOp {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Prepend => "prepend",
            Self::Append => "append",
            Self::Delete => "delete",
        }
    }
}

/// `key = value` in a `( ... )` metadata block, optionally as a list op.
#[derive(Debug, Clone, PartialEq)]
pub struct Metadata {
    pub op: Option<ListOp>,
    pub key: String,
    pub value: Value,
}

impl Metadata {
    pub fn new(key: impl Into<String>, value: Value) -> Self {
        Self {
            op: None,
            key: key.into(),
            value,
        }
    }

    /// `prepend <key> = <value>`.
    pub fn prepend(key: impl Into<String>, value: Value) -> Self {
        Self {
            op: Some(ListOp::Prepend),
            ..Self::new(key, value)
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Property {
    Attribute(Attribute),
    Relationship(Relationship),
}

/// `varying` (the default) or `uniform`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Variability {
    #[default]
    Varying,
    Uniform,
}

/// An attribute: a default value, time samples and connections.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Attribute {
    /// May contain namespaces, e.g. `primvars:st`.
    pub name: String,
    /// USD value type, e.g. `point3f[]`, `token`, `matrix4d`.
    pub type_name: String,
    pub variability: Variability,
    pub custom: bool,
    /// The default value. `None` declares the attribute without a value.
    pub value: Option<Value>,
    /// `(time, value)` in increasing time order.
    pub time_samples: Vec<(f64, Value)>,
    /// Absolute property paths, e.g. `/Mat/Tex.outputs:rgb`.
    pub connections: Vec<String>,
    pub metadata: Vec<Metadata>,
}

impl Attribute {
    /// An attribute with a default value.
    pub fn new(name: impl Into<String>, type_name: impl Into<String>, value: Value) -> Self {
        Self {
            name: name.into(),
            type_name: type_name.into(),
            value: Some(value),
            ..Self::default()
        }
    }

    /// An attribute declared without a value (useful with connections or
    /// time samples).
    pub fn declare(name: impl Into<String>, type_name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            type_name: type_name.into(),
            ..Self::default()
        }
    }

    pub fn uniform(mut self) -> Self {
        self.variability = Variability::Uniform;
        self
    }

    pub fn custom(mut self) -> Self {
        self.custom = true;
        self
    }

    /// Adds `interpolation = "<interpolation>"`.
    pub fn interpolation(self, interpolation: &str) -> Self {
        self.with_metadata(Metadata::new(
            "interpolation",
            Value::Token(interpolation.to_string()),
        ))
    }

    /// Adds `elementSize = <size>`.
    pub fn element_size(self, size: i64) -> Self {
        self.with_metadata(Metadata::new("elementSize", Value::Int(size)))
    }

    pub fn with_metadata(mut self, metadata: Metadata) -> Self {
        self.metadata.push(metadata);
        self
    }

    pub fn with_time_sample(mut self, time: f64, value: Value) -> Self {
        self.time_samples.push((time, value));
        self
    }

    pub fn with_connection(mut self, path: impl Into<String>) -> Self {
        self.connections.push(path.into());
        self
    }
}

/// A relationship and its target paths.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Relationship {
    pub name: String,
    pub custom: bool,
    /// Absolute prim or property paths, e.g. `/Root/Looks/Mat`.
    pub targets: Vec<String>,
    pub metadata: Vec<Metadata>,
}

impl Relationship {
    pub fn new(name: impl Into<String>, target: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            targets: vec![target.into()],
            ..Self::default()
        }
    }

    pub fn with_metadata(mut self, metadata: Metadata) -> Self {
        self.metadata.push(metadata);
        self
    }
}

/// A value. The attribute's `type_name` decides the USD type; the value only
/// carries the data, in single (`f32`) or double (`f64`) precision so that the
/// writer can print the shortest text that reads back to the same number.
///
/// Quaternions (`quatf`, `quatd`) are stored as `[real, i, j, k]`, the order
/// in which `.usda` writes them.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Bool(bool),
    Int(i64),
    Float(f32),
    Double(f64),
    Float2([f32; 2]),
    Float3([f32; 3]),
    Float4([f32; 4]),
    Double2([f64; 2]),
    Double3([f64; 3]),
    Double4([f64; 4]),
    /// Row-major; row 3 holds the translation (USD's convention).
    Matrix4d([[f64; 4]; 4]),
    Token(String),
    String(String),
    /// An asset path, written `@path@`.
    Asset(String),

    BoolArray(Vec<bool>),
    IntArray(Vec<i64>),
    FloatArray(Vec<f32>),
    DoubleArray(Vec<f64>),
    Float2Array(Vec<[f32; 2]>),
    Float3Array(Vec<[f32; 3]>),
    Float4Array(Vec<[f32; 4]>),
    Double3Array(Vec<[f64; 3]>),
    Matrix4dArray(Vec<[[f64; 4]; 4]>),
    TokenArray(Vec<String>),
    StringArray(Vec<String>),
    AssetArray(Vec<String>),
}

impl Value {
    /// The row-major identity matrix.
    pub const IDENTITY: [[f64; 4]; 4] = [
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ];
}
