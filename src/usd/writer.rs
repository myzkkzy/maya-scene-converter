//! Writes a [`Layer`] as `.usda` text (ADR 0002).
//!
//! The layout follows what OpenUSD itself writes: 4-space indentation, layer
//! metadata in a `( ... )` block, a blank line between sibling prims, and
//! numbers in the shortest form that reads back to the same value.

use std::fmt::{self, Write};
use std::path::Path;

use super::layer::{Attribute, Layer, Metadata, Prim, Property, Relationship, Value, Variability};
use crate::error::{Error, Result};

const INDENT: &str = "    ";

/// Returns the `.usda` text of `layer`.
pub fn to_usda(layer: &Layer) -> String {
    let mut out = String::new();
    write_layer(&mut out, layer).expect("writing to a String does not fail");
    out
}

/// Writes `layer` to the `.usda` file at `path`.
pub fn write_file(path: &Path, layer: &Layer) -> Result<()> {
    std::fs::write(path, to_usda(layer)).map_err(|source| Error::Write {
        path: path.to_path_buf(),
        source,
    })
}

fn write_layer(out: &mut String, layer: &Layer) -> fmt::Result {
    out.push_str("#usda 1.0\n");

    // Same order as OpenUSD: `doc` first, then the rest by name.
    let mut fields: Vec<(&str, String)> = Vec::new();
    if let Some(doc) = &layer.doc {
        fields.push(("doc", quote(doc)));
    }
    if let Some(name) = &layer.default_prim {
        fields.push(("defaultPrim", quote(name)));
    }
    let numbers = [
        ("endTimeCode", layer.end_time_code),
        ("framesPerSecond", layer.frames_per_second),
        ("metersPerUnit", layer.meters_per_unit),
        ("startTimeCode", layer.start_time_code),
        ("timeCodesPerSecond", layer.time_codes_per_second),
    ];
    for (key, value) in numbers {
        if let Some(value) = value {
            fields.push((key, fmt_f64(value)));
        }
    }
    if let Some(axis) = &layer.up_axis {
        fields.push(("upAxis", quote(axis)));
    }
    if !fields.is_empty() {
        out.push_str("(\n");
        for (key, value) in fields {
            writeln!(out, "{INDENT}{key} = {value}")?;
        }
        out.push_str(")\n");
    }

    for prim in &layer.root_prims {
        out.push('\n');
        write_prim(out, prim, 0)?;
    }
    Ok(())
}

fn write_prim(out: &mut String, prim: &Prim, depth: usize) -> fmt::Result {
    let pad = INDENT.repeat(depth);
    write!(out, "{pad}{}", prim.specifier.as_str())?;
    if let Some(type_name) = &prim.type_name {
        write!(out, " {type_name}")?;
    }
    write!(out, " {}", quote(&prim.name))?;
    write_metadata(out, &prim.metadata, depth)?;
    writeln!(out)?;
    writeln!(out, "{pad}{{")?;

    for property in &prim.properties {
        match property {
            Property::Attribute(attribute) => write_attribute(out, attribute, depth + 1)?,
            Property::Relationship(relationship) => {
                write_relationship(out, relationship, depth + 1)?
            }
        }
    }
    for (i, child) in prim.children.iter().enumerate() {
        if i > 0 || !prim.properties.is_empty() {
            writeln!(out)?;
        }
        write_prim(out, child, depth + 1)?;
    }

    writeln!(out, "{pad}}}")
}

/// Writes ` (\n  key = value\n)` after a prim or property header, or nothing.
fn write_metadata(out: &mut String, metadata: &[Metadata], depth: usize) -> fmt::Result {
    if metadata.is_empty() {
        return Ok(());
    }
    let pad = INDENT.repeat(depth);
    out.push_str(" (\n");
    for entry in metadata {
        write!(out, "{pad}{INDENT}")?;
        if let Some(op) = entry.op {
            write!(out, "{} ", op.as_str())?;
        }
        writeln!(out, "{} = {}", entry.key, fmt_value(&entry.value))?;
    }
    write!(out, "{pad})")
}

fn write_attribute(out: &mut String, attribute: &Attribute, depth: usize) -> fmt::Result {
    let pad = INDENT.repeat(depth);
    let mut head = String::new();
    if attribute.custom {
        head.push_str("custom ");
    }
    if attribute.variability == Variability::Uniform {
        head.push_str("uniform ");
    }
    write!(head, "{} {}", attribute.type_name, attribute.name)?;

    let only_declared = attribute.time_samples.is_empty() && attribute.connections.is_empty();
    if attribute.value.is_some() || only_declared || !attribute.metadata.is_empty() {
        write!(out, "{pad}{head}")?;
        if let Some(value) = &attribute.value {
            check_type(attribute, value);
            write!(out, " = {}", fmt_value(value))?;
        }
        write_metadata(out, &attribute.metadata, depth)?;
        writeln!(out)?;
    }

    if !attribute.time_samples.is_empty() {
        writeln!(out, "{pad}{head}.timeSamples = {{")?;
        for (time, value) in &attribute.time_samples {
            check_type(attribute, value);
            writeln!(
                out,
                "{pad}{INDENT}{}: {},",
                fmt_f64(*time),
                fmt_value(value)
            )?;
        }
        writeln!(out, "{pad}}}")?;
    }

    if !attribute.connections.is_empty() {
        writeln!(
            out,
            "{pad}{head}.connect = {}",
            fmt_paths(&attribute.connections)
        )?;
    }
    Ok(())
}

fn write_relationship(out: &mut String, relationship: &Relationship, depth: usize) -> fmt::Result {
    let pad = INDENT.repeat(depth);
    write!(out, "{pad}")?;
    if relationship.custom {
        out.push_str("custom ");
    }
    write!(out, "rel {}", relationship.name)?;
    if !relationship.targets.is_empty() {
        write!(out, " = {}", fmt_paths(&relationship.targets))?;
    }
    write_metadata(out, &relationship.metadata, depth)?;
    writeln!(out)
}

/// `</a>` for one path, `[</a>, </b>]` for several.
fn fmt_paths(paths: &[String]) -> String {
    match paths {
        [one] => format!("<{one}>"),
        _ => list(paths.iter().map(|p| format!("<{p}>"))),
    }
}

fn fmt_value(value: &Value) -> String {
    match value {
        Value::Bool(b) => b.to_string(),
        Value::Int(i) => i.to_string(),
        Value::Float(f) => fmt_f32(*f),
        Value::Double(d) => fmt_f64(*d),
        Value::Float2(v) => tuple_f32(v),
        Value::Float3(v) => tuple_f32(v),
        Value::Float4(v) => tuple_f32(v),
        Value::Double2(v) => tuple_f64(v),
        Value::Double3(v) => tuple_f64(v),
        Value::Double4(v) => tuple_f64(v),
        Value::Matrix4d(m) => matrix(m),
        Value::Token(s) | Value::String(s) => quote(s),
        Value::Asset(s) => asset(s),
        Value::BoolArray(a) => list(a.iter().map(bool::to_string)),
        Value::IntArray(a) => list(a.iter().map(i64::to_string)),
        Value::FloatArray(a) => list(a.iter().map(|f| fmt_f32(*f))),
        Value::DoubleArray(a) => list(a.iter().map(|d| fmt_f64(*d))),
        Value::Float2Array(a) => list(a.iter().map(|v| tuple_f32(v))),
        Value::Float3Array(a) => list(a.iter().map(|v| tuple_f32(v))),
        Value::Float4Array(a) => list(a.iter().map(|v| tuple_f32(v))),
        Value::Double3Array(a) => list(a.iter().map(|v| tuple_f64(v))),
        Value::Matrix4dArray(a) => list(a.iter().map(matrix)),
        Value::TokenArray(a) | Value::StringArray(a) => list(a.iter().map(|s| quote(s))),
        Value::AssetArray(a) => list(a.iter().map(|s| asset(s))),
    }
}

fn list(items: impl Iterator<Item = String>) -> String {
    format!("[{}]", items.collect::<Vec<_>>().join(", "))
}

fn tuple_f32(v: &[f32]) -> String {
    let parts: Vec<String> = v.iter().map(|f| fmt_f32(*f)).collect();
    format!("({})", parts.join(", "))
}

fn tuple_f64(v: &[f64]) -> String {
    let parts: Vec<String> = v.iter().map(|d| fmt_f64(*d)).collect();
    format!("({})", parts.join(", "))
}

/// `( (1, 0, 0, 0), (0, 1, 0, 0), (0, 0, 1, 0), (0, 0, 0, 1) )`
fn matrix(m: &[[f64; 4]; 4]) -> String {
    let rows: Vec<String> = m.iter().map(|row| tuple_f64(row)).collect();
    format!("( {} )", rows.join(", "))
}

/// The shortest decimal text that reads back to the same `f64`.
///
/// Rust's `Debug` already prints the shortest round-trip form and uses an
/// exponent for very large or small numbers; only the spelling of whole
/// numbers and NaN is changed to match `.usda` (`1` rather than `1.0`).
pub fn fmt_f64(value: f64) -> String {
    tidy_number(format!("{value:?}"))
}

/// Like [`fmt_f64`] for `f32`: `0.1f32` is written `0.1`, not
/// `0.10000000149011612`.
pub fn fmt_f32(value: f32) -> String {
    tidy_number(format!("{value:?}"))
}

fn tidy_number(mut text: String) -> String {
    if text == "NaN" {
        return "nan".into();
    }
    if text.ends_with(".0") {
        text.truncate(text.len() - 2);
    }
    // Negative zero (from inverted matrices and the like) reads as 0.
    if text == "-0" {
        return "0".into();
    }
    text
}

/// A double-quoted string with `\`, `"` and control characters escaped.
pub fn quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            // `\x` stands for one byte, so it is only right for ASCII.
            c if c.is_ascii_control() => {
                let _ = write!(out, "\\x{:02x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// `@path@`, or `@@@path@@@` when the path itself contains `@`. Asset paths
/// have no escapes for control characters, so those become `_`.
fn asset(path: &str) -> String {
    let path = path.replace(|c: char| c.is_control(), "_");
    if path.contains('@') {
        format!("@@@{}@@@", path.replace("@@@", "\\@@@"))
    } else {
        format!("@{path}@")
    }
}

/// Catches a value of the wrong kind for the attribute's type in debug
/// builds and tests (e.g. a `Float3Array` for `int[]`).
fn check_type(attribute: &Attribute, value: &Value) {
    debug_assert!(
        value_fits(&attribute.type_name, value),
        "attribute {} of type {} cannot hold {value:?}",
        attribute.name,
        attribute.type_name
    );
}

fn value_fits(type_name: &str, value: &Value) -> bool {
    let (base, is_array) = match type_name.strip_suffix("[]") {
        Some(base) => (base, true),
        None => (type_name, false),
    };
    use Value as V;
    match (base, is_array, value) {
        ("bool", false, V::Bool(_)) | ("bool", true, V::BoolArray(_)) => true,
        ("int" | "uint" | "int64" | "uint64" | "uchar", false, V::Int(_))
        | ("int" | "uint" | "int64" | "uint64" | "uchar", true, V::IntArray(_)) => true,
        ("float" | "half", false, V::Float(_)) | ("float" | "half", true, V::FloatArray(_)) => true,
        ("double" | "timecode", false, V::Double(_))
        | ("double" | "timecode", true, V::DoubleArray(_)) => true,
        ("float2" | "half2" | "texCoord2f" | "texCoord2h", false, V::Float2(_))
        | ("float2" | "half2" | "texCoord2f" | "texCoord2h", true, V::Float2Array(_)) => true,
        ("double2" | "texCoord2d", false, V::Double2(_)) => true,
        (
            "float3" | "half3" | "point3f" | "point3h" | "normal3f" | "normal3h" | "vector3f"
            | "vector3h" | "color3f" | "color3h" | "texCoord3f",
            array,
            v,
        ) => matches!(
            (array, v),
            (false, V::Float3(_)) | (true, V::Float3Array(_))
        ),
        ("double3" | "point3d" | "normal3d" | "vector3d" | "color3d" | "texCoord3d", array, v) => {
            matches!(
                (array, v),
                (false, V::Double3(_)) | (true, V::Double3Array(_))
            )
        }
        ("float4" | "half4" | "color4f" | "color4h" | "quatf" | "quath", array, v) => {
            matches!(
                (array, v),
                (false, V::Float4(_)) | (true, V::Float4Array(_))
            )
        }
        ("double4" | "color4d" | "quatd", false, V::Double4(_)) => true,
        ("matrix4d", false, V::Matrix4d(_)) | ("matrix4d", true, V::Matrix4dArray(_)) => true,
        ("token", false, V::Token(_)) | ("token", true, V::TokenArray(_)) => true,
        ("string", false, V::String(_)) | ("string", true, V::StringArray(_)) => true,
        ("asset", false, V::Asset(_)) | ("asset", true, V::AssetArray(_)) => true,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::usd::layer::{ListOp, Specifier};

    #[test]
    fn empty_layer() {
        assert_eq!(to_usda(&Layer::default()), "#usda 1.0\n");
    }

    #[test]
    fn layer_metadata_in_openusd_order() {
        let layer = Layer {
            doc: Some("Converted by msc".into()),
            default_prim: Some("Root".into()),
            up_axis: Some("Y".into()),
            meters_per_unit: Some(0.01),
            time_codes_per_second: Some(24.0),
            frames_per_second: Some(24.0),
            start_time_code: Some(1.0),
            end_time_code: Some(120.0),
            root_prims: vec![Prim::new("Xform", "Root")],
        };
        let expected = r#"#usda 1.0
(
    doc = "Converted by msc"
    defaultPrim = "Root"
    endTimeCode = 120
    framesPerSecond = 24
    metersPerUnit = 0.01
    startTimeCode = 1
    timeCodesPerSecond = 24
    upAxis = "Y"
)

def Xform "Root"
{
}
"#;
        assert_eq!(to_usda(&layer), expected);
    }

    #[test]
    fn prims_properties_and_children() {
        let cube = Prim::new("Mesh", "pCube1")
            .with_attribute(Attribute::new(
                "faceVertexCounts",
                "int[]",
                Value::IntArray(vec![3]),
            ))
            .with_attribute(Attribute::new(
                "faceVertexIndices",
                "int[]",
                Value::IntArray(vec![0, 1, 2]),
            ))
            .with_attribute(Attribute::new(
                "points",
                "point3f[]",
                Value::Float3Array(vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.5, -0.25]]),
            ))
            .with_attribute(
                Attribute::new(
                    "primvars:st",
                    "texCoord2f[]",
                    Value::Float2Array(vec![[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]]),
                )
                .interpolation("faceVarying"),
            )
            .with_attribute(
                Attribute::new("subdivisionScheme", "token", Value::Token("none".into())).uniform(),
            )
            .with_relationship(Relationship::new(
                "material:binding",
                "/Root/Looks/lambert1",
            ));
        let root = Prim::new("Xform", "Root")
            .with_metadata(Metadata::new("kind", Value::Token("component".into())))
            .with_child(cube)
            .with_child(Prim::new("Scope", "Looks"));
        let layer = Layer {
            root_prims: vec![root],
            ..Layer::default()
        };
        let expected = r#"#usda 1.0

def Xform "Root" (
    kind = "component"
)
{
    def Mesh "pCube1"
    {
        int[] faceVertexCounts = [3]
        int[] faceVertexIndices = [0, 1, 2]
        point3f[] points = [(0, 0, 0), (1, 0, 0), (0, 1.5, -0.25)]
        texCoord2f[] primvars:st = [(0, 0), (1, 0), (0, 1)] (
            interpolation = "faceVarying"
        )
        uniform token subdivisionScheme = "none"
        rel material:binding = </Root/Looks/lambert1>
    }

    def Scope "Looks"
    {
    }
}
"#;
        assert_eq!(to_usda(&layer), expected);
    }

    #[test]
    fn blank_line_between_properties_and_children() {
        let prim = Prim::new("Xform", "A")
            .with_attribute(Attribute::new(
                "xformOpOrder",
                "token[]",
                Value::TokenArray(vec!["xformOp:transform".into()]),
            ))
            .with_child(Prim::new("Xform", "B"));
        let mut out = String::new();
        write_prim(&mut out, &prim, 0).unwrap();
        assert_eq!(
            out,
            "def Xform \"A\"\n{\n    token[] xformOpOrder = [\"xformOp:transform\"]\n\n    def Xform \"B\"\n    {\n    }\n}\n"
        );
    }

    #[test]
    fn specifiers_and_typeless_prims() {
        let prim = Prim {
            specifier: Specifier::Over,
            name: "Root".into(),
            ..Prim::default()
        };
        let mut out = String::new();
        write_prim(&mut out, &prim, 0).unwrap();
        assert_eq!(out, "over \"Root\"\n{\n}\n");
    }

    #[test]
    fn prim_list_op_metadata() {
        let prim = Prim::new("Mesh", "body").with_metadata(Metadata::prepend(
            "apiSchemas",
            Value::TokenArray(vec!["SkelBindingAPI".into()]),
        ));
        assert_eq!(prim.metadata[0].op, Some(ListOp::Prepend));
        let mut out = String::new();
        write_prim(&mut out, &prim, 0).unwrap();
        assert_eq!(
            out,
            "def Mesh \"body\" (\n    prepend apiSchemas = [\"SkelBindingAPI\"]\n)\n{\n}\n"
        );
    }

    #[test]
    fn matrix_values() {
        let mut m = Value::IDENTITY;
        m[3] = [1.0, 2.0, 3.0, 1.0];
        let attr = Attribute::new("xformOp:transform", "matrix4d", Value::Matrix4d(m));
        let mut out = String::new();
        write_attribute(&mut out, &attr, 0).unwrap();
        assert_eq!(
            out,
            "matrix4d xformOp:transform = ( (1, 0, 0, 0), (0, 1, 0, 0), (0, 0, 1, 0), (1, 2, 3, 1) )\n"
        );

        let attr = Attribute::new(
            "bindTransforms",
            "matrix4d[]",
            Value::Matrix4dArray(vec![Value::IDENTITY]),
        )
        .uniform();
        let mut out = String::new();
        write_attribute(&mut out, &attr, 0).unwrap();
        assert_eq!(
            out,
            "uniform matrix4d[] bindTransforms = [( (1, 0, 0, 0), (0, 1, 0, 0), (0, 0, 1, 0), (0, 0, 0, 1) )]\n"
        );
    }

    #[test]
    fn time_samples() {
        let attr = Attribute::declare("xformOp:translate", "double3")
            .with_time_sample(1.0, Value::Double3([0.0, 0.0, 0.0]))
            .with_time_sample(1.5, Value::Double3([0.5, 1.0, 0.0]));
        let mut out = String::new();
        write_attribute(&mut out, &attr, 1).unwrap();
        assert_eq!(
            out,
            "    double3 xformOp:translate.timeSamples = {\n        1: (0, 0, 0),\n        1.5: (0.5, 1, 0),\n    }\n"
        );
    }

    #[test]
    fn default_value_and_time_samples_together() {
        let attr = Attribute::new("radius", "double", Value::Double(1.0))
            .with_time_sample(0.0, Value::Double(2.0));
        let mut out = String::new();
        write_attribute(&mut out, &attr, 0).unwrap();
        assert_eq!(
            out,
            "double radius = 1\ndouble radius.timeSamples = {\n    0: 2,\n}\n"
        );
    }

    #[test]
    fn connections() {
        let attr = Attribute::declare("inputs:diffuseColor", "color3f")
            .with_connection("/Looks/Mat/Tex.outputs:rgb");
        let mut out = String::new();
        write_attribute(&mut out, &attr, 0).unwrap();
        assert_eq!(
            out,
            "color3f inputs:diffuseColor.connect = </Looks/Mat/Tex.outputs:rgb>\n"
        );

        let attr = Attribute::declare("outputs:surface", "token")
            .with_connection("/A.outputs:surface")
            .with_connection("/B.outputs:surface");
        let mut out = String::new();
        write_attribute(&mut out, &attr, 0).unwrap();
        assert_eq!(
            out,
            "token outputs:surface.connect = [</A.outputs:surface>, </B.outputs:surface>]\n"
        );
    }

    #[test]
    fn declared_attribute_without_value() {
        let attr = Attribute::declare("outputs:surface", "token").custom();
        let mut out = String::new();
        write_attribute(&mut out, &attr, 0).unwrap();
        assert_eq!(out, "custom token outputs:surface\n");
    }

    #[test]
    fn element_size_metadata() {
        let attr = Attribute::new(
            "primvars:skel:jointWeights",
            "float[]",
            Value::FloatArray(vec![0.75, 0.25]),
        )
        .interpolation("vertex")
        .element_size(2);
        let mut out = String::new();
        write_attribute(&mut out, &attr, 0).unwrap();
        assert_eq!(
            out,
            "float[] primvars:skel:jointWeights = [0.75, 0.25] (\n    interpolation = \"vertex\"\n    elementSize = 2\n)\n"
        );
    }

    #[test]
    fn relationships() {
        let mut rel = Relationship::new("skel:joints", "/A");
        rel.targets.push("/B".into());
        let mut out = String::new();
        write_relationship(&mut out, &rel, 0).unwrap();
        assert_eq!(out, "rel skel:joints = [</A>, </B>]\n");

        let rel = Relationship {
            name: "proxyPrim".into(),
            ..Relationship::default()
        };
        let mut out = String::new();
        write_relationship(&mut out, &rel, 0).unwrap();
        assert_eq!(out, "rel proxyPrim\n");

        let rel = Relationship::new("material:binding", "/M").with_metadata(Metadata::new(
            "bindMaterialAs",
            Value::Token("strongerThanDescendants".into()),
        ));
        let mut out = String::new();
        write_relationship(&mut out, &rel, 0).unwrap();
        assert_eq!(
            out,
            "rel material:binding = </M> (\n    bindMaterialAs = \"strongerThanDescendants\"\n)\n"
        );
    }

    #[test]
    fn scalar_and_string_values() {
        assert_eq!(fmt_value(&Value::Bool(true)), "true");
        assert_eq!(fmt_value(&Value::Int(-3)), "-3");
        assert_eq!(
            fmt_value(&Value::Float4([1.0, 0.0, 0.0, 0.0])),
            "(1, 0, 0, 0)"
        );
        assert_eq!(
            fmt_value(&Value::Asset("tex/a b.png".into())),
            "@tex/a b.png@"
        );
        assert_eq!(fmt_value(&Value::Asset("a@b.png".into())), "@@@a@b.png@@@");
        assert_eq!(
            fmt_value(&Value::StringArray(vec!["a".into(), "テクスチャ".into()])),
            "[\"a\", \"テクスチャ\"]"
        );
        assert_eq!(fmt_value(&Value::IntArray(vec![])), "[]");
    }

    #[test]
    fn strings_are_escaped() {
        assert_eq!(quote(r#"C:\tex\"a".png"#), r#""C:\\tex\\\"a\".png""#);
        assert_eq!(quote("a\nb\tc\u{1}"), r#""a\nb\tc\x01""#);
    }

    #[test]
    fn numbers_use_the_shortest_round_trip_form() {
        assert_eq!(fmt_f64(1.0), "1");
        assert_eq!(fmt_f64(-0.0), "0");
        assert_eq!(fmt_f64(0.01), "0.01");
        assert_eq!(fmt_f64(1.0 / 3.0), "0.3333333333333333");
        assert_eq!(fmt_f64(1e-10), "1e-10");
        assert_eq!(fmt_f64(1e300), "1e300");
        assert_eq!(fmt_f64(f64::NAN), "nan");
        assert_eq!(fmt_f64(f64::INFINITY), "inf");
        assert_eq!(fmt_f64(f64::NEG_INFINITY), "-inf");
        assert_eq!(fmt_f32(0.1), "0.1");
        assert_eq!(fmt_f32(1.0 / 3.0), "0.33333334");
    }

    #[test]
    fn numbers_read_back_to_the_same_value() {
        let doubles = [
            0.1,
            1.0 / 3.0,
            -123456.789,
            f64::MIN_POSITIVE,
            f64::MAX,
            5e-324,
            0.30000000000000004,
        ];
        for d in doubles {
            assert_eq!(fmt_f64(d).parse::<f64>().unwrap(), d, "{d:?}");
        }
        let floats = [
            0.1f32,
            1.0 / 3.0,
            -0.0001,
            f32::MAX,
            f32::MIN_POSITIVE,
            1e-45,
        ];
        for f in floats {
            assert_eq!(fmt_f32(f).parse::<f32>().unwrap(), f, "{f:?}");
        }
    }

    #[test]
    fn type_check_accepts_matching_values() {
        assert!(value_fits("point3f[]", &Value::Float3Array(vec![])));
        assert!(value_fits("quatf[]", &Value::Float4Array(vec![])));
        assert!(value_fits("color3f", &Value::Float3([1.0, 1.0, 1.0])));
        assert!(value_fits("matrix4d", &Value::Matrix4d(Value::IDENTITY)));
        assert!(!value_fits("int[]", &Value::Float3Array(vec![])));
        assert!(!value_fits("point3f", &Value::Float3Array(vec![])));
        assert!(!value_fits("point3d[]", &Value::Float3Array(vec![])));
    }

    #[test]
    #[should_panic(expected = "cannot hold")]
    fn wrong_value_type_panics_in_debug_builds() {
        let attr = Attribute::new("points", "point3f[]", Value::IntArray(vec![1]));
        write_attribute(&mut String::new(), &attr, 0).unwrap();
    }

    #[test]
    fn writes_a_file() {
        let dir = std::env::temp_dir().join(format!("msc-writer-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("a.usda");
        write_file(&path, &Layer::default()).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "#usda 1.0\n");
        std::fs::remove_dir_all(&dir).unwrap();

        let missing = dir.join("no/such/dir/a.usda");
        assert!(matches!(
            write_file(&missing, &Layer::default()),
            Err(Error::Write { .. })
        ));
    }
}
