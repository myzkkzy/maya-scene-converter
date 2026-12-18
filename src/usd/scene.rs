//! The model (hierarchy and meshes) as a USD [`Layer`].
//!
//! - Each transform becomes an `Xform` with one `xformOp:transform` matrix
//!   (its local matrix). Only transforms with a mesh somewhere below them
//!   are written.
//! - Each mesh becomes a `Mesh` prim under its transform. A mesh instanced
//!   under several transforms is written under each of them.
//! - Prim names are made valid and unique among siblings (ADR 0015).

use std::collections::HashMap;

use glam::DVec3;

use super::layer::{Attribute, Layer, Prim, Value};
use super::name::NameRegistry;
use crate::scene::graph::NodeId;
use crate::scene::model::{Hierarchy, Mesh, Transform, Units, usd_rows};

/// Builds the layer for `hierarchy` and `meshes`. The layer metadata
/// (units, up axis) is set with [`set_units`].
pub fn scene_layer(hierarchy: &Hierarchy, meshes: &[Mesh]) -> Layer {
    let by_node: HashMap<NodeId, &Mesh> = meshes.iter().map(|m| (m.node, m)).collect();
    let mut names = NameRegistry::new();
    let root_prims: Vec<Prim> = hierarchy
        .roots
        .iter()
        .filter_map(|t| transform_prim(t, &by_node, &mut names))
        .collect();
    Layer {
        default_prim: match root_prims.as_slice() {
            [only] => Some(only.name.clone()),
            _ => None,
        },
        root_prims,
        ..Layer::default()
    }
}

/// Sets the layer metadata for `units`: `metersPerUnit`, `upAxis`, and
/// `timeCodesPerSecond` = `framesPerSecond` (one time code per Maya frame).
pub fn set_units(layer: &mut Layer, units: &Units) {
    layer.meters_per_unit = Some(units.meters_per_unit);
    layer.up_axis = Some(units.up_axis.token().to_string());
    layer.time_codes_per_second = Some(units.frames_per_second);
    layer.frames_per_second = Some(units.frames_per_second);
}

fn transform_prim(
    t: &Transform,
    meshes: &HashMap<NodeId, &Mesh>,
    names: &mut NameRegistry,
) -> Option<Prim> {
    let mut child_names = NameRegistry::new();
    let mut children: Vec<Prim> = t
        .shapes
        .iter()
        .filter_map(|id| meshes.get(id))
        .map(|m| mesh_prim(m, child_names.unique(&m.name)))
        .collect();
    children.extend(
        t.children
            .iter()
            .filter_map(|c| transform_prim(c, meshes, &mut child_names)),
    );
    if children.is_empty() {
        return None;
    }

    let mut op_order = vec!["xformOp:transform".to_string()];
    if !t.inherits_transform {
        op_order.insert(0, "!resetXformStack!".into());
    }
    let mut prim = Prim::new("Xform", names.unique(&t.name)).with_attribute(Attribute::new(
        "xformOp:transform",
        "matrix4d",
        Value::Matrix4d(usd_rows(&t.local)),
    ));
    prim = prim.with_attribute(
        Attribute::new("xformOpOrder", "token[]", Value::TokenArray(op_order)).uniform(),
    );
    if !t.visible {
        prim = prim.with_attribute(invisible());
    }
    prim.children = children;
    Some(prim)
}

fn invisible() -> Attribute {
    Attribute::new("visibility", "token", Value::Token("invisible".into()))
}

fn f3(v: DVec3) -> [f32; 3] {
    [v.x as f32, v.y as f32, v.z as f32]
}

fn mesh_prim(mesh: &Mesh, name: String) -> Prim {
    let ints = |v: &[u32]| Value::IntArray(v.iter().map(|&i| i64::from(i)).collect());
    let (lo, hi) = mesh.points.iter().fold(
        (DVec3::splat(f64::MAX), DVec3::splat(f64::MIN)),
        |(lo, hi), p| (lo.min(*p), hi.max(*p)),
    );
    let mut prim = Prim::new("Mesh", name)
        .with_attribute(
            Attribute::new("doubleSided", "bool", Value::Bool(mesh.double_sided)).uniform(),
        )
        .with_attribute(Attribute::new(
            "extent",
            "float3[]",
            Value::Float3Array(vec![f3(lo), f3(hi)]),
        ))
        .with_attribute(Attribute::new(
            "faceVertexCounts",
            "int[]",
            ints(&mesh.face_vertex_counts),
        ))
        .with_attribute(Attribute::new(
            "faceVertexIndices",
            "int[]",
            ints(&mesh.face_vertex_indices),
        ))
        .with_attribute(
            Attribute::new(
                "normals",
                "normal3f[]",
                Value::Float3Array(mesh.normals.iter().map(|n| f3(*n)).collect()),
            )
            .interpolation("faceVarying"),
        )
        .with_attribute(Attribute::new(
            "points",
            "point3f[]",
            Value::Float3Array(mesh.points.iter().map(|p| f3(*p)).collect()),
        ));
    // The first UV set is `primvars:st`, the next `primvars:st1`, ...
    for (i, set) in mesh.uv_sets.iter().enumerate() {
        let primvar = if i == 0 {
            "primvars:st".to_string()
        } else {
            format!("primvars:st{i}")
        };
        prim = prim
            .with_attribute(
                Attribute::new(
                    primvar.clone(),
                    "texCoord2f[]",
                    Value::Float2Array(
                        set.values
                            .iter()
                            .map(|[u, v]| [*u as f32, *v as f32])
                            .collect(),
                    ),
                )
                .interpolation("faceVarying"),
            )
            .with_attribute(Attribute::new(
                format!("{primvar}:indices"),
                "int[]",
                ints(&set.indices),
            ));
    }
    prim = prim.with_attribute(
        Attribute::new("subdivisionScheme", "token", Value::Token("none".into())).uniform(),
    );
    if !mesh.visible {
        prim = prim.with_attribute(invisible());
    }
    prim
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::build::{dag, mesh};
    use crate::ma;
    use crate::scene;
    use crate::usd::writer::to_usda;

    fn usda(text: &str) -> String {
        let built = scene::from_ma(&ma::parse(text.as_bytes()).unwrap());
        let mut warnings = Vec::new();
        let h = dag::build_hierarchy(&built.graph, &mut warnings);
        let meshes = mesh::build_meshes(&built.graph, &mut warnings);
        assert!(warnings.is_empty(), "{warnings:?}");
        to_usda(&scene_layer(&h, &meshes))
    }

    const TRIANGLE: &str = r#"createNode transform -n "grp";
	setAttr ".t" -type "double3" 0 1 0 ;
createNode transform -n "tri" -p "grp";
createNode mesh -n "triShape" -p "tri";
	setAttr -s 3 ".vt[0:2]" 0 0 0 1 0 0 0 0 -1;
	setAttr -s 3 ".ed[0:2]" 0 1 0 1 2 0 2 0 0;
	setAttr ".fc[0]" -type "polyFaces"
		f 3 0 1 2
		mu 0 3 0 1 2;
	setAttr ".uvst[0].uvsn" -type "string" "map1";
	setAttr -s 3 ".uvst[0].uvsp[0:2]" -type "float2" 0 0 1 0 0 1;
createNode transform -n "empty";
createNode camera -n "emptyShape" -p "empty";
"#;

    #[test]
    fn writes_xforms_and_meshes() {
        let expected = r#"#usda 1.0
(
    defaultPrim = "grp"
)

def Xform "grp"
{
    matrix4d xformOp:transform = ( (1, 0, 0, 0), (0, 1, 0, 0), (0, 0, 1, 0), (0, 1, 0, 1) )
    uniform token[] xformOpOrder = ["xformOp:transform"]

    def Xform "tri"
    {
        matrix4d xformOp:transform = ( (1, 0, 0, 0), (0, 1, 0, 0), (0, 0, 1, 0), (0, 0, 0, 1) )
        uniform token[] xformOpOrder = ["xformOp:transform"]

        def Mesh "triShape"
        {
            uniform bool doubleSided = true
            float3[] extent = [(0, 0, -1), (1, 0, 0)]
            int[] faceVertexCounts = [3]
            int[] faceVertexIndices = [0, 1, 2]
            normal3f[] normals = [(0, 1, 0), (0, 1, 0), (0, 1, 0)] (
                interpolation = "faceVarying"
            )
            point3f[] points = [(0, 0, 0), (1, 0, 0), (0, 0, -1)]
            texCoord2f[] primvars:st = [(0, 0), (1, 0), (0, 1)] (
                interpolation = "faceVarying"
            )
            int[] primvars:st:indices = [0, 1, 2]
            uniform token subdivisionScheme = "none"
        }
    }
}
"#;
        assert_eq!(usda(TRIANGLE), expected);
    }

    #[test]
    fn hidden_nodes_and_reset_xform_stack() {
        let text = TRIANGLE.replace(
            "createNode transform -n \"tri\" -p \"grp\";",
            "createNode transform -n \"tri\" -p \"grp\";\n\tsetAttr \".it\" no;\n\tsetAttr \".v\" no;",
        );
        let out = usda(&text);
        assert!(out.contains(
            "uniform token[] xformOpOrder = [\"!resetXformStack!\", \"xformOp:transform\"]\n        token visibility = \"invisible\""
        ), "{out}");
    }

    #[test]
    fn names_are_sanitized_and_unique() {
        let text = TRIANGLE
            .replace("\"tri\"", "\"ns:tri\"")
            .replace("-p \"tri\"", "-p \"ns:tri\"")
            + "createNode transform -n \"ns_tri\" -p \"grp\";\ncreateNode mesh -n \"s2\" -p \"ns_tri\";\n";
        // The second mesh has no shape: only check the names that are written.
        let built = scene::from_ma(&ma::parse(text.as_bytes()).unwrap());
        let mut warnings = Vec::new();
        let h = dag::build_hierarchy(&built.graph, &mut warnings);
        let mut meshes = mesh::build_meshes(&built.graph, &mut warnings);
        let mut copy = meshes[0].clone();
        copy.node = built.graph.find("s2").unwrap();
        meshes.push(copy);
        let layer = scene_layer(&h, &meshes);
        let names: Vec<&str> = layer.root_prims[0]
            .children
            .iter()
            .map(|p| p.name.as_str())
            .collect();
        assert_eq!(names, ["ns_tri", "ns_tri_1"]);
    }

    #[test]
    fn units_become_layer_metadata() {
        let mut layer = Layer::default();
        set_units(
            &mut layer,
            &Units {
                meters_per_unit: 0.01,
                frames_per_second: 30.0,
                up_axis: crate::scene::model::UpAxis::Z,
            },
        );
        assert_eq!(
            to_usda(&layer),
            "#usda 1.0\n(\n    framesPerSecond = 30\n    metersPerUnit = 0.01\n    timeCodesPerSecond = 30\n    upAxis = \"Z\"\n)\n"
        );
    }
}
