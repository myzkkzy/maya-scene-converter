//! Attribute values and attribute paths of the node graph.
//!
//! Values keep Maya's types as written in the scene (ADR 0004); `.ma` and
//! `.mb` both produce them. Paths such as `.uvst[0].uvsp[0:13]` are parsed
//! into [`AttrPath`], with long attribute names turned into short ones.

use std::fmt;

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

/// An element index or range of a multi attribute: `[3]` or `[0:13]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Index {
    One(u32),
    /// Inclusive range `[start:end]`.
    Range(u32, u32),
}

impl Index {
    /// The first element.
    pub fn start(self) -> u32 {
        match self {
            Self::One(i) | Self::Range(i, _) => i,
        }
    }

    /// The last element (inclusive).
    pub fn end(self) -> u32 {
        match self {
            Self::One(i) | Self::Range(_, i) => i,
        }
    }

    /// Number of elements.
    pub fn count(self) -> usize {
        (self.end() - self.start()) as usize + 1
    }

    pub fn contains(self, i: u32) -> bool {
        (self.start()..=self.end()).contains(&i)
    }
}

impl fmt::Display for Index {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::One(i) => write!(f, "[{i}]"),
            Self::Range(a, b) => write!(f, "[{a}:{b}]"),
        }
    }
}

/// One `.name[index]` part of an attribute path.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Segment {
    /// The short attribute name.
    pub name: String,
    pub index: Option<Index>,
}

/// An attribute path relative to a node, e.g. `uvst[0].uvsp[0:13]`.
///
/// Names are stored as short names: the long names in [`short_name`]'s
/// table are converted when parsing, so `.instObjGroups[0]` and `.iog[0]`
/// are the same path.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AttrPath {
    pub segments: Vec<Segment>,
}

impl AttrPath {
    /// Parses `.uvst[0].uvsp[0:13]` (the leading `.` is optional).
    pub fn parse(text: &str) -> Result<Self, String> {
        let body = text.strip_prefix('.').unwrap_or(text);
        if body.is_empty() {
            return Err(format!("empty attribute path {text:?}"));
        }
        let segments = body
            .split('.')
            .map(|part| parse_segment(part).ok_or_else(|| format!("bad attribute path {text:?}")))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Self { segments })
    }

    /// The name of the first segment, e.g. `uvst` for `uvst[0].uvsp`.
    pub fn root(&self) -> &str {
        &self.segments[0].name
    }

    /// The index of the last segment.
    pub fn last_index(&self) -> Option<Index> {
        self.segments.last().and_then(|s| s.index)
    }

    /// The same path without the last segment's index: `uvst[0].uvsp` for
    /// `uvst[0].uvsp[0:13]`.
    pub fn without_last_index(&self) -> Self {
        let mut path = self.clone();
        if let Some(last) = path.segments.last_mut() {
            last.index = None;
        }
        path
    }

    /// The path with `index` on its last segment.
    pub fn with_last_index(&self, index: Index) -> Self {
        let mut path = self.clone();
        if let Some(last) = path.segments.last_mut() {
            last.index = Some(index);
        }
        path
    }

    /// Whether `self` is `other` or one of its children:
    /// `iog[0].og[1]` starts with `iog[0]` and with `iog`
    /// (a segment without an index matches any index).
    pub fn starts_with(&self, other: &AttrPath) -> bool {
        other.segments.len() <= self.segments.len()
            && self
                .segments
                .iter()
                .zip(&other.segments)
                .all(|(a, b)| a.name == b.name && (b.index.is_none() || a.index == b.index))
    }
}

impl fmt::Display for AttrPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (i, segment) in self.segments.iter().enumerate() {
            if i > 0 {
                f.write_str(".")?;
            }
            f.write_str(&segment.name)?;
            if let Some(index) = segment.index {
                write!(f, "{index}")?;
            }
        }
        Ok(())
    }
}

fn parse_segment(part: &str) -> Option<Segment> {
    let (name, index) = match part.split_once('[') {
        None => (part, None),
        Some((name, rest)) => {
            let inner = rest.strip_suffix(']')?;
            let index = match inner.split_once(':') {
                None => Index::One(inner.parse().ok()?),
                Some((a, b)) => {
                    let (a, b) = (a.parse().ok()?, b.parse().ok()?);
                    if a > b {
                        return None;
                    }
                    Index::Range(a, b)
                }
            };
            (name, Some(index))
        }
    };
    let valid = name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    valid.then(|| Segment {
        name: short_name(name).to_string(),
        index,
    })
}

/// The short name of a built-in attribute given by its long name, or `name`
/// itself.
///
/// Maya writes short names in `.ma`, but long names are valid too. Only the
/// attributes the converter reads are listed, and only long names that mean
/// the same attribute on every node type (e.g. not `matrix`, which is `m` on
/// a transform but `ma` on a skinCluster).
pub fn short_name(name: &str) -> &str {
    match name {
        // DAG nodes and sets
        "visibility" => "v",
        "intermediateObject" => "io",
        "instObjGroups" => "iog",
        "objectGroups" => "og",
        "objectGrpCompList" => "gcl",
        "dagSetMembers" => "dsm",
        "placeHolderList" => "phl",
        "worldMatrix" => "wm",
        "worldInverseMatrix" => "wim",
        "parentMatrix" => "pm",
        // transform and joint
        "translate" => "t",
        "translateX" => "tx",
        "translateY" => "ty",
        "translateZ" => "tz",
        "rotate" => "r",
        "rotateX" => "rx",
        "rotateY" => "ry",
        "rotateZ" => "rz",
        "scale" => "s",
        "scaleX" => "sx",
        "scaleY" => "sy",
        "scaleZ" => "sz",
        "shear" => "sh",
        "rotateOrder" => "ro",
        "rotatePivot" => "rp",
        "rotatePivotTranslate" => "rpt",
        "scalePivot" => "sp",
        "scalePivotTranslate" => "spt",
        "rotateAxis" => "ra",
        "inheritsTransform" => "it",
        "jointOrient" => "jo",
        "segmentScaleCompensate" => "ssc",
        // mesh
        "vrts" => "vt",
        "edge" => "ed",
        "face" => "fc",
        "normals" => "n",
        "uvSet" => "uvst",
        "uvSetName" => "uvsn",
        "uvSetPoints" => "uvsp",
        "currentUVSet" => "cuvs",
        "pnts" => "pt",
        "inMesh" => "i",
        "outMesh" => "o",
        "worldMesh" => "w",
        _ => name,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn path(text: &str) -> AttrPath {
        AttrPath::parse(text).unwrap()
    }

    #[test]
    fn parses_segments_and_indices() {
        let p = path(".uvst[0].uvsp[0:13]");
        assert_eq!(p.segments.len(), 2);
        assert_eq!(p.root(), "uvst");
        assert_eq!(p.segments[0].index, Some(Index::One(0)));
        assert_eq!(p.last_index(), Some(Index::Range(0, 13)));
        assert_eq!(p.to_string(), "uvst[0].uvsp[0:13]");
        assert_eq!(path("wl[3].w[1]").to_string(), "wl[3].w[1]");
        assert_eq!(path(".v").to_string(), "v");
    }

    #[test]
    fn long_names_become_short_names() {
        assert_eq!(path(".instObjGroups[0]"), path(".iog[0]"));
        assert_eq!(
            path(".uvSet[0].uvSetPoints[2]").to_string(),
            "uvst[0].uvsp[2]"
        );
        // Unknown names are kept as written.
        assert_eq!(path(".myCustomAttr").to_string(), "myCustomAttr");
    }

    #[test]
    fn rejects_malformed_paths() {
        for bad in ["", ".", ".a[", ".a[x]", ".a[3:1]", ".a..b", ".1a", ".a[1]b"] {
            assert!(AttrPath::parse(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn index_helpers() {
        let r = Index::Range(2, 5);
        assert_eq!((r.start(), r.end(), r.count()), (2, 5, 4));
        assert!(r.contains(5) && !r.contains(6));
        assert_eq!(Index::One(7).count(), 1);
    }

    #[test]
    fn path_helpers() {
        let p = path("uvst[0].uvsp[0:13]");
        assert_eq!(p.without_last_index().to_string(), "uvst[0].uvsp");
        assert_eq!(
            path("dsm").with_last_index(Index::One(2)).to_string(),
            "dsm[2]"
        );
        assert!(path("iog[0].og[1]").starts_with(&path("iog[0]")));
        assert!(path("iog[0].og[1]").starts_with(&path("iog")));
        assert!(!path("iog[1]").starts_with(&path("iog[0]")));
        assert!(!path("iog").starts_with(&path("iog[0]")));
        assert!(!path("v").starts_with(&path("vt")));
    }

    #[test]
    fn values_convert_maya_words() {
        assert_eq!(Value::Bare("yes".into()).as_f64(), Some(1.0));
        assert_eq!(Value::Bare("-0.5".into()).as_f64(), Some(-0.5));
        assert_eq!(Value::Bare("off".into()).as_bool(), Some(false));
        assert_eq!(Value::Str("1".into()).as_i64(), None);
    }
}
