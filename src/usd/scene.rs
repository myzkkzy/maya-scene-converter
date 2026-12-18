//! The model (hierarchy, meshes, materials) as a USD [`Layer`].
//!
//! - Each transform becomes an `Xform` with one `xformOp:transform` matrix
//!   (its local matrix). Only transforms with a mesh somewhere below them
//!   are written.
//! - Each mesh becomes a `Mesh` prim under its transform. A mesh instanced
//!   under several transforms is written under each of them.
//! - Materials become `Material` prims in a `Looks` scope: under the root
//!   prim when there is one, at the top otherwise (ADR 0018). A mesh binds
//!   its material with `material:binding`; materials of some faces go on
//!   `GeomSubset`s (family `materialBind`).
//! - Prim names are made valid and unique among siblings (ADR 0015).

use std::collections::HashMap;

use glam::DVec3;

use super::layer::{Attribute, Layer, Metadata, Prim, Relationship, Value};
use super::name::NameRegistry;
use crate::scene::graph::NodeId;
use crate::scene::model::{
    Hierarchy, Material, MaterialBinding, Mesh, Surface, Texture, Transform, Units, UvTransform,
    usd_rows,
};

/// Name of the scope that holds the materials.
const LOOKS: &str = "Looks";

/// What the prim builders look up.
struct Context<'a> {
    meshes: HashMap<NodeId, &'a Mesh>,
    /// shadingEngine -> path of its `Material` prim.
    material_paths: HashMap<NodeId, String>,
    material_names: HashMap<NodeId, String>,
}

/// Builds the layer for `hierarchy`, `meshes` and the `materials` they use.
/// The layer metadata (units, up axis) is set with [`set_units`].
pub fn scene_layer(hierarchy: &Hierarchy, meshes: &[Mesh], materials: &[Material]) -> Layer {
    let mut ctx = Context {
        meshes: meshes.iter().map(|m| (m.node, m)).collect(),
        material_paths: HashMap::new(),
        material_names: HashMap::new(),
    };
    let roots: Vec<&Transform> = hierarchy
        .roots
        .iter()
        .filter(|t| has_mesh(t, &ctx))
        .collect();

    // Names of the root prims, and where the materials go.
    let mut names = NameRegistry::new();
    let single_root = roots.len() == 1;
    let top_looks = (!single_root && !materials.is_empty()).then(|| names.unique(LOOKS));
    let root_names: Vec<String> = roots.iter().map(|t| names.unique(&t.name)).collect();
    let looks_path = match &top_looks {
        Some(name) => format!("/{name}"),
        None => format!("/{}/{LOOKS}", root_names.first().map_or("", String::as_str)),
    };
    let mut material_names = NameRegistry::new();
    let mut looks = Prim::new("Scope", LOOKS);
    for m in materials {
        let name = material_names.unique(&m.name);
        ctx.material_paths
            .insert(m.engine, format!("{looks_path}/{name}"));
        ctx.material_names.insert(m.engine, name.clone());
        looks
            .children
            .push(material_prim(name, &looks_path, &m.surface));
    }

    let mut root_prims: Vec<Prim> = roots
        .iter()
        .zip(root_names)
        .map(|(t, name)| {
            let reserve = (single_root && !materials.is_empty()).then_some(LOOKS);
            transform_prim(t, name, &ctx, reserve)
        })
        .collect();
    if !materials.is_empty() {
        match top_looks {
            Some(name) => {
                looks.name = name;
                root_prims.push(looks);
            }
            None => {
                if let Some(root) = root_prims.first_mut() {
                    root.children.push(looks);
                }
            }
        }
    }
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

/// Whether a mesh is written somewhere below `t`.
fn has_mesh(t: &Transform, ctx: &Context) -> bool {
    t.shapes.iter().any(|id| ctx.meshes.contains_key(id))
        || t.children.iter().any(|c| has_mesh(c, ctx))
}

/// The `Xform` for `t`, which must have a mesh below it. `reserve` is a
/// child name to keep free (for the `Looks` scope).
fn transform_prim(t: &Transform, name: String, ctx: &Context, reserve: Option<&str>) -> Prim {
    let mut child_names = NameRegistry::new();
    if let Some(reserved) = reserve {
        child_names.unique(reserved);
    }
    let mut children: Vec<Prim> = t
        .shapes
        .iter()
        .filter_map(|id| ctx.meshes.get(id))
        .map(|m| {
            let instance = m.parents.iter().position(|&p| p == t.node).unwrap_or(0);
            mesh_prim(
                m,
                child_names.unique(&m.name),
                m.materials.get(instance),
                ctx,
            )
        })
        .collect();
    children.extend(
        t.children
            .iter()
            .filter(|c| has_mesh(c, ctx))
            .map(|c| transform_prim(c, child_names.unique(&c.name), ctx, None)),
    );

    let mut op_order = vec!["xformOp:transform".to_string()];
    if !t.inherits_transform {
        op_order.insert(0, "!resetXformStack!".into());
    }
    let mut prim = Prim::new("Xform", name).with_attribute(Attribute::new(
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
    prim
}

/// Name of the UsdPreviewSurface shader prim inside each material.
const PREVIEW_SURFACE: &str = "PreviewSurface";

/// Name of the UV reader shader prim in materials with textures.
const UV_READER: &str = "stReader";

/// A `Material` named `name` in the scope at `looks_path`, with one
/// UsdPreviewSurface shader.
fn material_prim(name: String, looks_path: &str, surface: &Surface) -> Prim {
    let material_path = format!("{looks_path}/{name}");
    let shader_path = format!("{material_path}/{PREVIEW_SURFACE}");
    let mut names = NameRegistry::new();
    names.unique(PREVIEW_SURFACE);
    let mut children = Vec::new();
    // `UsdPreviewSurface input -> texture output path`.
    let mut connections: HashMap<&str, String> = HashMap::new();
    if surface.textures.iter().next().is_some() {
        let reader = names.unique(UV_READER);
        let reader_output = format!("{material_path}/{reader}.outputs:result");
        children.push(uv_reader(&reader));
        for (input, texture) in surface.textures.iter() {
            let mut st = reader_output.clone();
            if let Some(transform) = &texture.transform {
                let place = names.unique(&format!("{}_place2d", texture.name));
                st = format!("{material_path}/{place}.outputs:result");
                children.push(uv_transform(&place, transform, &reader_output));
            }
            let prim_name = names.unique(&texture.name);
            let (output, _) = texture.output.attribute();
            connections.insert(
                input,
                format!("{material_path}/{prim_name}.outputs:{output}"),
            );
            children.push(uv_texture(&prim_name, texture, &st));
        }
    }

    let color = |c: [f64; 3]| Value::Float3(c.map(|v| v as f32));
    let float = |v: f64| Value::Float(v as f32);
    let input = |name: &str, type_name: &str, value: Value| {
        let attribute = Attribute::new(format!("inputs:{name}"), type_name, value);
        match connections.get(name) {
            Some(path) => attribute.with_connection(path.clone()),
            None => attribute,
        }
    };
    let mut shader = Prim::new("Shader", PREVIEW_SURFACE)
        .with_attribute(
            Attribute::new("info:id", "token", Value::Token("UsdPreviewSurface".into())).uniform(),
        )
        .with_attribute(input("clearcoat", "float", float(surface.clearcoat)))
        .with_attribute(input(
            "diffuseColor",
            "color3f",
            color(surface.diffuse_color),
        ))
        .with_attribute(input(
            "emissiveColor",
            "color3f",
            color(surface.emissive_color),
        ))
        .with_attribute(input("ior", "float", float(surface.ior)))
        .with_attribute(input("metallic", "float", float(surface.metallic)));
    if let Some(path) = connections.get("normal") {
        shader = shader.with_attribute(
            Attribute::declare("inputs:normal", "normal3f").with_connection(path.clone()),
        );
    }
    let shader = shader
        .with_attribute(input("opacity", "float", float(surface.opacity)))
        .with_attribute(input("roughness", "float", float(surface.roughness)))
        .with_attribute(input(
            "specularColor",
            "color3f",
            color(surface.specular_color),
        ))
        .with_attribute(input(
            "useSpecularWorkflow",
            "int",
            Value::Int(i64::from(surface.use_specular_workflow)),
        ))
        .with_attribute(Attribute::declare("outputs:surface", "token"));
    let mut material = Prim::new("Material", name)
        .with_attribute(
            Attribute::declare("outputs:surface", "token")
                .with_connection(format!("{shader_path}.outputs:surface")),
        )
        .with_child(shader);
    for child in children {
        material = material.with_child(child);
    }
    material
}

/// `uniform token info:id = "<id>"`
fn shader_id(id: &str) -> Attribute {
    Attribute::new("info:id", "token", Value::Token(id.into())).uniform()
}

/// Reads the first UV set (`primvars:st`).
fn uv_reader(name: &str) -> Prim {
    Prim::new("Shader", name)
        .with_attribute(shader_id("UsdPrimvarReader_float2"))
        .with_attribute(Attribute::new(
            "inputs:varname",
            "string",
            Value::String("st".into()),
        ))
        .with_attribute(Attribute::declare("outputs:result", "float2"))
}

/// A place2dTexture's repeat, offset and rotation, applied to `st`.
fn uv_transform(name: &str, transform: &UvTransform, st: &str) -> Prim {
    let float2 = |v: [f64; 2]| Value::Float2(v.map(|x| x as f32));
    Prim::new("Shader", name)
        .with_attribute(shader_id("UsdTransform2d"))
        .with_attribute(Attribute::declare("inputs:in", "float2").with_connection(st))
        .with_attribute(Attribute::new(
            "inputs:rotation",
            "float",
            Value::Float(transform.rotation as f32),
        ))
        .with_attribute(Attribute::new(
            "inputs:scale",
            "float2",
            float2(transform.scale),
        ))
        .with_attribute(Attribute::new(
            "inputs:translation",
            "float2",
            float2(transform.translation),
        ))
        .with_attribute(Attribute::declare("outputs:result", "float2"))
}

/// A file node, reading the UVs from `st`.
fn uv_texture(name: &str, texture: &Texture, st: &str) -> Prim {
    let float4 = |v: [f64; 4]| Value::Float4(v.map(|x| x as f32));
    let token = |v: &str| Value::Token(v.into());
    let mut prim = Prim::new("Shader", name)
        .with_attribute(shader_id("UsdUVTexture"))
        .with_attribute(Attribute::new(
            "inputs:file",
            "asset",
            Value::Asset(texture.asset.clone()),
        ));
    if texture.bias != [0.0; 4] {
        prim = prim.with_attribute(Attribute::new(
            "inputs:bias",
            "float4",
            float4(texture.bias),
        ));
    }
    if texture.scale != [1.0; 4] {
        prim = prim.with_attribute(Attribute::new(
            "inputs:scale",
            "float4",
            float4(texture.scale),
        ));
    }
    let (output, output_type) = texture.output.attribute();
    prim.with_attribute(Attribute::new(
        "inputs:sourceColorSpace",
        "token",
        token(texture.color_space.token()),
    ))
    .with_attribute(Attribute::declare("inputs:st", "float2").with_connection(st))
    .with_attribute(Attribute::new(
        "inputs:wrapS",
        "token",
        token(texture.wrap[0].token()),
    ))
    .with_attribute(Attribute::new(
        "inputs:wrapT",
        "token",
        token(texture.wrap[1].token()),
    ))
    .with_attribute(Attribute::declare(format!("outputs:{output}"), output_type))
}

/// Adds `MaterialBindingAPI` and `material:binding` to `prim`.
fn bind(prim: Prim, path: &str) -> Prim {
    prim.with_metadata(Metadata::prepend(
        "apiSchemas",
        Value::TokenArray(vec!["MaterialBindingAPI".into()]),
    ))
    .with_relationship(Relationship::new("material:binding", path))
}

/// Binds the materials of `binding` on the mesh `prim`.
fn bind_materials(mut prim: Prim, binding: &MaterialBinding, ctx: &Context) -> Prim {
    if let Some(path) = binding.whole.and_then(|e| ctx.material_paths.get(&e)) {
        prim = bind(prim, path);
    }
    if binding.face_groups.is_empty() {
        return prim;
    }
    prim = prim.with_attribute(
        Attribute::new(
            "subsetFamily:materialBind:familyType",
            "token",
            Value::Token("nonOverlapping".into()),
        )
        .uniform(),
    );
    let mut names = NameRegistry::new();
    for child in &prim.children {
        names.unique(&child.name);
    }
    for group in &binding.face_groups {
        let (Some(path), Some(name)) = (
            ctx.material_paths.get(&group.engine),
            ctx.material_names.get(&group.engine),
        ) else {
            continue;
        };
        let subset = Prim::new("GeomSubset", names.unique(name))
            .with_attribute(
                Attribute::new("elementType", "token", Value::Token("face".into())).uniform(),
            )
            .with_attribute(
                Attribute::new("familyName", "token", Value::Token("materialBind".into()))
                    .uniform(),
            )
            .with_attribute(Attribute::new(
                "indices",
                "int[]",
                Value::IntArray(group.faces.iter().map(|&f| i64::from(f)).collect()),
            ));
        prim.children.push(bind(subset, path));
    }
    prim
}

fn invisible() -> Attribute {
    Attribute::new("visibility", "token", Value::Token("invisible".into()))
}

fn f3(v: DVec3) -> [f32; 3] {
    [v.x as f32, v.y as f32, v.z as f32]
}

fn mesh_prim(mesh: &Mesh, name: String, binding: Option<&MaterialBinding>, ctx: &Context) -> Prim {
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
    match binding {
        Some(binding) => bind_materials(prim, binding, ctx),
        None => prim,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::build::{dag, mesh, shading};
    use crate::ma;
    use crate::scene;
    use crate::usd::writer::to_usda;

    fn usda(text: &str) -> String {
        let built = scene::from_ma(&ma::parse(text.as_bytes()).unwrap());
        let mut warnings = Vec::new();
        let h = dag::build_hierarchy(&built.graph, &mut warnings);
        let mut meshes = mesh::build_meshes(&built.graph, &mut warnings);
        let materials = shading::assign_materials(&built.graph, &mut meshes, &mut warnings);
        assert!(warnings.is_empty(), "{warnings:?}");
        to_usda(&scene_layer(&h, &meshes, &materials))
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
        let layer = scene_layer(&h, &meshes, &[]);
        let names: Vec<&str> = layer.root_prims[0]
            .children
            .iter()
            .map(|p| p.name.as_str())
            .collect();
        assert_eq!(names, ["ns_tri", "ns_tri_1"]);
    }

    /// A triangle mesh under the root transform `root`, bound to `mat`.
    fn bound_triangle(root: &str, child: &str) -> String {
        format!(
            r#"createNode transform -n "{root}";
createNode transform -n "{child}" -p "{root}";
createNode mesh -n "{child}Shape" -p "{child}";
	setAttr -s 3 ".vt[0:2]" 0 0 0 1 0 0 0 0 -1;
	setAttr -s 3 ".ed[0:2]" 0 1 0 1 2 0 2 0 0;
	setAttr ".fc[0]" -type "polyFaces"
		f 3 0 1 2;
connectAttr "{child}Shape.iog" "matSG.dsm" -na;
"#
        )
    }

    const MATERIAL: &str = "createNode lambert -n \"mat\";\ncreateNode shadingEngine -n \"matSG\";\nconnectAttr \"mat.oc\" \"matSG.ss\";\n";

    #[test]
    fn looks_goes_under_the_single_root() {
        // A transform named `Looks` gives way to the scope.
        let out = usda(&(MATERIAL.to_string() + &bound_triangle("grp", "Looks")));
        assert!(out.contains("defaultPrim = \"grp\""), "{out}");
        assert!(out.contains("def Xform \"Looks_1\""), "{out}");
        assert!(
            out.contains("rel material:binding = </grp/Looks/mat>"),
            "{out}"
        );
        assert!(
            out.contains("    def Scope \"Looks\"\n    {\n        def Material \"mat\""),
            "{out}"
        );
    }

    #[test]
    fn looks_goes_to_the_top_with_several_roots() {
        let out =
            usda(&(MATERIAL.to_string() + &bound_triangle("a", "t1") + &bound_triangle("b", "t2")));
        assert!(!out.contains("defaultPrim"), "{out}");
        assert!(out.contains("rel material:binding = </Looks/mat>"), "{out}");
        assert!(
            out.contains("\ndef Scope \"Looks\"\n{\n    def Material \"mat\""),
            "{out}"
        );
        // One material for both meshes.
        assert_eq!(out.matches("def Material").count(), 1);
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
