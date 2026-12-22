//! Which material each face of a mesh uses (#13).
//!
//! Maya assigns materials through the shadingEngine's `dagSetMembers`:
//!
//! - The whole mesh: `shape.instObjGroups[i]` -> `SG.dagSetMembers[n]`.
//! - Some faces: `shape.instObjGroups[i].objectGroups[k]` -> `SG.dagSetMembers[n]`.
//!   The faces are the component list `shape.iog[i].og[k].gcl`
//!   (`f[0:5]`, ...), or else the `inputComponents` of the groupParts node
//!   fed by the group's groupId.
//!
//! `i` is the instance: the `i`-th DAG parent of the shape. Other sets
//! connected the same way (selection sets: `objectSet`) are not materials and
//! are ignored.
//!
//! The surface shader becomes UsdPreviewSurface inputs ([`surface`]; the
//! table is in docs/architecture.md).

use std::collections::HashMap;

use crate::scene::attr::{AttrData, AttrPath, Index};
use crate::scene::graph::{NodeGraph, NodeId};
use glam::DVec3;

use super::dag::{scalar, vec3};
use super::texture;
use crate::scene::graph::Node;
use crate::scene::model::{FaceGroup, Material, MaterialBinding, Mesh, Surface};

/// Fills [`Mesh::materials`] of every mesh and returns the materials they
/// use, in order of first use.
pub fn assign_materials(
    graph: &NodeGraph,
    meshes: &mut [Mesh],
    warnings: &mut Vec<String>,
) -> Vec<Material> {
    let mut materials: Vec<Material> = Vec::new();
    for mesh in meshes.iter_mut() {
        mesh.materials = (0..mesh.parents.len().max(1))
            .map(|instance| binding(graph, mesh, instance as u32, warnings))
            .collect();
        let used = mesh.materials.iter().flat_map(|b| {
            b.whole
                .into_iter()
                .chain(b.face_groups.iter().map(|g| g.engine))
        });
        for engine in used {
            if materials.iter().all(|m| m.engine != engine) {
                let name = material_name(graph, engine);
                let surface = surface(graph, engine, &name, warnings);
                materials.push(Material {
                    engine,
                    name,
                    surface,
                });
            }
        }
    }
    materials
}

/// The surface shader's name, or the shadingEngine's.
///
/// Maya does not save the default connection `lambert1` ->
/// `initialShadingGroup.surfaceShader`, so that engine is named `lambert1`.
fn material_name(graph: &NodeGraph, engine: NodeId) -> String {
    let node = graph.node(engine);
    surface_shader(graph, engine)
        .map(|s| graph.node(s).name.clone())
        .unwrap_or_else(|| match node.name.as_str() {
            "initialShadingGroup" => "lambert1".to_string(),
            name => name.to_string(),
        })
}

/// The node connected to the shadingEngine's `surfaceShader`.
fn surface_shader(graph: &NodeGraph, engine: NodeId) -> Option<NodeId> {
    let ss = AttrPath::parse("ss").expect("valid path");
    graph.inputs(engine, &ss).next().map(|c| c.source.node)
}

/// The surface shader of `engine` as UsdPreviewSurface inputs. Shaders that
/// cannot be converted become grey ([`Surface::default`]) with a warning.
///
/// File textures connected to the shader are added as [`Surface::textures`]
/// ([`texture`]).
pub fn surface(
    graph: &NodeGraph,
    engine: NodeId,
    name: &str,
    warnings: &mut Vec<String>,
) -> Surface {
    let Some(shader) = surface_shader(graph, engine) else {
        if graph.node(engine).name == "initialShadingGroup" {
            // lambert1 with its default values.
            return lambert_family(None, "lambert");
        }
        warnings.push(format!(
            "material {name}: the shading group has no surface shader; using grey"
        ));
        return Surface::default();
    };
    let node = graph.node(shader);
    let mut surface = match node.node_type.as_str() {
        t @ ("lambert" | "blinn" | "phong") => lambert_family(Some(node), t),
        t @ ("standardSurface" | "aiStandardSurface") => standard_surface(node, t),
        other => {
            warnings.push(format!(
                "material {name}: shader type {other} is not supported; using grey"
            ));
            return Surface::default();
        }
    };
    surface.textures = texture::surface_textures(graph, shader, name, warnings);
    surface
}

/// Maya's lambert, and blinn and phong, which add a highlight to it.
/// `None` is a lambert with default values (Maya's lambert1).
fn lambert_family(node: Option<&Node>, node_type: &str) -> Surface {
    let float =
        |names: &[&str], default: f64| node.map_or(default, |n| float_attr(n, names, default));
    let color = |names: &[(&str, [&str; 3])], default: f64| {
        node.map_or([default; 3], |n| color_attr(n, names, default))
    };
    let color_value = color(
        &[
            ("c", ["cr", "cg", "cb"]),
            ("color", ["colorR", "colorG", "colorB"]),
        ],
        0.5,
    );
    let diffuse = float(&["dc", "diffuse"], 0.8);
    let transparency = color(
        &[
            ("it", ["itr", "itg", "itb"]),
            (
                "transparency",
                ["transparencyR", "transparencyG", "transparencyB"],
            ),
        ],
        0.0,
    );
    let incandescence = color(
        &[
            ("ic", ["icr", "icg", "icb"]),
            (
                "incandescence",
                ["incandescenceR", "incandescenceG", "incandescenceB"],
            ),
        ],
        0.0,
    );
    let mut surface = Surface {
        diffuse_color: color_value.map(|c| c * diffuse),
        emissive_color: incandescence,
        opacity: (1.0 - mean(transparency)).clamp(0.0, 1.0),
        ..Surface::default()
    };
    if node_type != "lambert" {
        surface.specular_color = color(
            &[
                ("sc", ["scr", "scg", "scb"]),
                (
                    "specularColor",
                    ["specularColorR", "specularColorG", "specularColorB"],
                ),
            ],
            0.5,
        );
        surface.roughness = if node_type == "blinn" {
            float(&["ec", "eccentricity"], 0.3)
        } else {
            // Phong's cosine power n as a GGX alpha of sqrt(2 / (n + 2)),
            // and roughness = sqrt(alpha).
            let power = float(&["cp", "cosinePower"], 20.0).max(0.0);
            (2.0 / (power + 2.0)).powf(0.25)
        }
        .clamp(0.0, 1.0);
    }
    surface
}

/// Maya's standardSurface and Arnold's aiStandardSurface (metalness
/// workflow).
fn standard_surface(node: &Node, node_type: &str) -> Surface {
    // The two nodes split the default base color differently: 1.0 x 0.8 and
    // 0.8 x 1.0.
    let (base_default, color_default) = if node_type == "standardSurface" {
        (1.0, 0.8)
    } else {
        (0.8, 1.0)
    };
    let base = float_attr(node, &["b", "base"], base_default);
    let base_color = color_attr(
        node,
        &[
            ("bc", ["bcr", "bcg", "bcb"]),
            ("baseColor", ["baseColorR", "baseColorG", "baseColorB"]),
            ("base_color", ["base_colorR", "base_colorG", "base_colorB"]),
        ],
        color_default,
    );
    let emission = float_attr(node, &["e", "emission"], 0.0);
    let emission_color = color_attr(
        node,
        &[
            ("ec", ["ecr", "ecg", "ecb"]),
            (
                "emissionColor",
                ["emissionColorR", "emissionColorG", "emissionColorB"],
            ),
            (
                "emission_color",
                ["emission_colorR", "emission_colorG", "emission_colorB"],
            ),
        ],
        1.0,
    );
    let opacity = color_attr(
        node,
        &[
            ("op", ["opr", "opg", "opb"]),
            ("opacity", ["opacityR", "opacityG", "opacityB"]),
        ],
        1.0,
    );
    Surface {
        diffuse_color: base_color.map(|c| c * base),
        emissive_color: emission_color.map(|c| c * emission),
        use_specular_workflow: false,
        specular_color: [0.0; 3],
        metallic: float_attr(node, &["m", "metalness"], 0.0).clamp(0.0, 1.0),
        roughness: float_attr(
            node,
            &["sr", "specularRoughness", "specular_roughness"],
            0.2,
        )
        .clamp(0.0, 1.0),
        ior: float_attr(node, &["sior", "specularIOR", "specular_IOR"], 1.5),
        clearcoat: float_attr(node, &["ct", "coat"], 0.0).clamp(0.0, 1.0),
        opacity: mean(opacity).clamp(0.0, 1.0),
        ..Surface::default()
    }
}

/// The first of `names` that is set on `node`, or `default`.
pub(super) fn float_attr(node: &Node, names: &[&str], default: f64) -> f64 {
    names
        .iter()
        .find_map(|name| scalar(node, name))
        .unwrap_or(default)
}

/// The first `(compound, children)` of `names` that is set on `node`, or
/// `default` in every channel.
pub(super) fn color_attr(node: &Node, names: &[(&str, [&str; 3])], default: f64) -> [f64; 3] {
    let unset = DVec3::splat(f64::NAN);
    names
        .iter()
        .map(|&(compound, children)| vec3(node, compound, children, unset))
        .find(|v| !v.is_nan_mask().all())
        .map_or([default; 3], |v| {
            // A compound set only through some children keeps the default
            // in the others.
            [v.x, v.y, v.z].map(|c| if c.is_nan() { default } else { c })
        })
}

fn mean(c: [f64; 3]) -> f64 {
    (c[0] + c[1] + c[2]) / 3.0
}

fn binding(
    graph: &NodeGraph,
    mesh: &Mesh,
    instance: u32,
    warnings: &mut Vec<String>,
) -> MaterialBinding {
    let label = graph.path(mesh.node);
    let iog = AttrPath::parse("iog").expect("valid path");
    let mut result = MaterialBinding::default();
    // Maya face -> the engine it was assigned to.
    let mut face_engine: HashMap<u32, NodeId> = HashMap::new();
    let mut overlapping = 0;

    for c in graph.outputs(mesh.node, &iog) {
        let engine = c.destination.node;
        if graph.node(engine).node_type != "shadingEngine" || c.destination.attr.root() != "dsm" {
            continue;
        }
        let segments = &c.source.attr.segments;
        if instance_of(segments[0].index) != Some(instance) {
            continue;
        }
        match &segments[1..] {
            [] => {
                if result.whole.is_some_and(|w| w != engine) {
                    warnings.push(format!(
                        "{label}: the mesh is in several shading groups; using the first"
                    ));
                } else {
                    result.whole = Some(engine);
                }
            }
            [og] if og.name == "og" => {
                let Some(Index::One(group)) = og.index else {
                    continue;
                };
                let Some(components) = group_components(graph, mesh.node, instance, group) else {
                    warnings.push(format!(
                        "{label}: the faces of object group {group} are not stored; its material is not applied"
                    ));
                    continue;
                };
                let (faces, other) = parse_faces(&components, &mesh.face_sources);
                if other > 0 {
                    warnings.push(format!(
                        "{label}: {other} non-face components in a shading group are ignored"
                    ));
                }
                for f in faces {
                    if face_engine.insert(f, engine).is_some_and(|e| e != engine) {
                        overlapping += 1;
                    }
                }
            }
            _ => {}
        }
    }
    if overlapping > 0 {
        warnings.push(format!(
            "{label}: {overlapping} faces are in several shading groups; using the last"
        ));
    }

    // Maya faces -> the mesh's faces, grouped by engine in first-use order.
    let mut groups: Vec<FaceGroup> = Vec::new();
    for (face, source) in mesh.face_sources.iter().enumerate() {
        let Some(&engine) = face_engine.get(source) else {
            continue;
        };
        match groups.iter_mut().find(|g| g.engine == engine) {
            Some(g) => g.faces.push(face as u32),
            None => groups.push(FaceGroup {
                engine,
                faces: vec![face as u32],
            }),
        }
    }
    // One group over every face is the same as a whole-mesh assignment.
    if let [only] = groups.as_slice() {
        if only.faces.len() == mesh.face_sources.len() {
            result.whole = Some(only.engine);
            groups.clear();
        }
    }
    result.face_groups = groups;
    result
}

/// The instance an `iog` index names: no index is the first instance.
fn instance_of(index: Option<Index>) -> Option<u32> {
    match index {
        None => Some(0),
        Some(Index::One(i)) => Some(i),
        Some(Index::Range(..)) => None,
    }
}

/// The component list of object group `group` of instance `instance`.
fn group_components(
    graph: &NodeGraph,
    shape: NodeId,
    instance: u32,
    group: u32,
) -> Option<Vec<String>> {
    let node = graph.node(shape);
    let gcl = format!(".iog[{instance}].og[{group}].gcl");
    if let Some(AttrData::ComponentList(list)) = node.attr(&gcl) {
        return Some(list.clone());
    }
    // The first instance is also written without an index (`.iog.og[0]`).
    if instance == 0 {
        if let Some(AttrData::ComponentList(list)) = node.attr(&format!(".iog.og[{group}].gcl")) {
            return Some(list.clone());
        }
    }
    // Else the groupParts node that the group's groupId feeds.
    let group_id = graph
        .connections_into(shape)
        .filter(|c| match c.destination.attr.segments.as_slice() {
            [iog, og, gid] => {
                iog.name == "iog"
                    && instance_of(iog.index) == Some(instance)
                    && og.name == "og"
                    && og.index == Some(Index::One(group))
                    && gid.name == "gid"
            }
            _ => false,
        })
        .map(|c| c.source.node)
        .find(|&n| graph.node(n).node_type == "groupId")?;
    let id = AttrPath::parse("id").expect("valid path");
    graph
        .outputs(group_id, &id)
        .filter(|c| graph.node(c.destination.node).node_type == "groupParts")
        .find_map(|c| match graph.node(c.destination.node).attr(".ic") {
            Some(AttrData::ComponentList(list)) => Some(list.clone()),
            _ => None,
        })
}

/// The Maya faces in `components` (`f[3]`, `f[0:5]`, `f[*]`), and the number
/// of other components (vertices, edges...). `present` are the mesh's faces in
/// rising order; others are left out.
fn parse_faces(components: &[String], present: &[u32]) -> (Vec<u32>, usize) {
    let mut faces = Vec::new();
    let mut other = 0;
    for c in components {
        let Some(inner) = c.strip_prefix("f[").and_then(|r| r.strip_suffix(']')) else {
            other += 1;
            continue;
        };
        let range = match inner.split_once(':') {
            _ if inner == "*" => Some((0, u32::MAX)),
            None => inner.parse().ok().map(|i| (i, i)),
            Some((a, b)) => a.parse().ok().zip(b.parse().ok()),
        };
        match range {
            Some((a, b)) if a <= b => {
                let first = present.partition_point(|&f| f < a);
                let end = present.partition_point(|&f| f <= b);
                faces.extend(&present[first..end]);
            }
            Some(_) => {}
            None => other += 1,
        }
    }
    (faces, other)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::build::mesh::build_meshes;
    use crate::ma;
    use crate::scene;

    fn assign(text: &str) -> (Vec<Mesh>, Vec<Material>, Vec<String>) {
        let built = scene::from_ma(&ma::parse(text.as_bytes()).unwrap());
        assert!(built.warnings.is_empty(), "{:?}", built.warnings);
        let mut warnings = Vec::new();
        let mut meshes = build_meshes(&built.graph, &mut warnings);
        let materials = assign_materials(&built.graph, &mut meshes, &mut warnings);
        (meshes, materials, warnings)
    }

    /// Two quads side by side (faces 0 and 1), without materials.
    const TWO_QUADS: &str = r#"createNode transform -n "p";
createNode mesh -n "pShape" -p "p";
	setAttr -s 6 ".vt[0:5]" 0 0 0 1 0 0 2 0 0 0 0 -1 1 0 -1 2 0 -1;
	setAttr -s 7 ".ed[0:6]" 0 1 0 1 2 0 3 4 0 4 5 0 0 3 0 1 4 0 2 5 0;
	setAttr ".fc[0]" -type "polyFaces"
		f 4 0 5 -3 -5
		f 4 1 6 -4 -6;
createNode lambert -n "red";
createNode shadingEngine -n "redSG";
createNode lambert -n "blue";
createNode shadingEngine -n "blueSG";
connectAttr "red.oc" "redSG.ss";
connectAttr "blue.oc" "blueSG.ss";
"#;

    #[test]
    fn whole_mesh() {
        let text = TWO_QUADS.to_string() + "connectAttr \"pShape.iog\" \"redSG.dsm\" -na;\n";
        let (meshes, materials, warnings) = assign(&text);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(meshes[0].materials.len(), 1);
        let b = &meshes[0].materials[0];
        assert_eq!(b.whole, Some(materials[0].engine));
        assert!(b.face_groups.is_empty());
        assert_eq!(materials.len(), 1);
        assert_eq!(materials[0].name, "red");
    }

    #[test]
    fn per_face_from_the_component_list() {
        let text = TWO_QUADS.to_string()
            + r#"	setAttr -s 2 "pShape.iog[0].og";
	setAttr "pShape.iog[0].og[0].gcl" -type "componentList" 1 "f[0]";
	setAttr "pShape.iog[0].og[1].gcl" -type "componentList" 1 "f[1]";
createNode groupId -n "gid1";
createNode groupId -n "gid2";
connectAttr "gid1.id" "pShape.iog.og[0].gid";
connectAttr "gid2.id" "pShape.iog.og[1].gid";
connectAttr "pShape.iog.og[0]" "blueSG.dsm" -na;
connectAttr "pShape.iog.og[1]" "redSG.dsm" -na;
"#;
        let (meshes, materials, warnings) = assign(&text);
        assert!(warnings.is_empty(), "{warnings:?}");
        let names: Vec<&str> = materials.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(names, ["blue", "red"]);
        let b = &meshes[0].materials[0];
        assert_eq!(b.whole, None);
        assert_eq!(
            b.face_groups,
            vec![
                FaceGroup {
                    engine: materials[0].engine,
                    faces: vec![0]
                },
                FaceGroup {
                    engine: materials[1].engine,
                    faces: vec![1]
                },
            ]
        );
    }

    #[test]
    fn per_face_from_group_parts() {
        let text = TWO_QUADS.to_string()
            + r#"createNode groupId -n "gid1";
createNode groupParts -n "gp1";
	setAttr ".ic" -type "componentList" 1 "f[1]";
connectAttr "gid1.id" "gp1.gi";
connectAttr "gid1.id" "pShape.iog.og[0].gid";
connectAttr "pShape.iog.og[0]" "blueSG.dsm" -na;
connectAttr "pShape.iog" "redSG.dsm" -na;
"#;
        let (meshes, materials, warnings) = assign(&text);
        assert!(warnings.is_empty(), "{warnings:?}");
        let b = &meshes[0].materials[0];
        let red = materials.iter().find(|m| m.name == "red").unwrap().engine;
        let blue = materials.iter().find(|m| m.name == "blue").unwrap().engine;
        assert_eq!(b.whole, Some(red));
        assert_eq!(
            b.face_groups,
            vec![FaceGroup {
                engine: blue,
                faces: vec![1]
            }]
        );
    }

    #[test]
    fn one_group_over_all_faces_is_the_whole_mesh() {
        let text = TWO_QUADS.to_string()
            + r#"	setAttr "pShape.iog[0].og[0].gcl" -type "componentList" 1 "f[*]";
connectAttr "pShape.iog.og[0]" "blueSG.dsm" -na;
"#;
        let (meshes, materials, _) = assign(&text);
        let b = &meshes[0].materials[0];
        assert_eq!(b.whole, Some(materials[0].engine));
        assert!(b.face_groups.is_empty());
    }

    #[test]
    fn selection_sets_are_not_materials() {
        let text = TWO_QUADS.to_string()
            + "createNode objectSet -n \"set1\";\nconnectAttr \"pShape.iog\" \"set1.dsm\" -na;\n";
        let (meshes, materials, warnings) = assign(&text);
        assert!(warnings.is_empty());
        assert!(materials.is_empty());
        assert_eq!(meshes[0].materials, vec![MaterialBinding::default()]);
    }

    #[test]
    fn missing_components_are_warned_about() {
        let text = TWO_QUADS.to_string() + "connectAttr \"pShape.iog.og[3]\" \"blueSG.dsm\" -na;\n";
        let (meshes, _, warnings) = assign(&text);
        assert_eq!(meshes[0].materials, vec![MaterialBinding::default()]);
        assert_eq!(
            warnings,
            vec![
                "|p|pShape: the faces of object group 3 are not stored; its material is not applied"
            ]
        );
    }

    #[test]
    fn each_instance_has_its_own_materials() {
        let text = TWO_QUADS.to_string()
            + "createNode transform -n \"q\";\nparent -s -nc -r -add \"|p|pShape\" \"q\";\nconnectAttr \"pShape.iog[0]\" \"redSG.dsm\" -na;\nconnectAttr \"pShape.iog[1]\" \"blueSG.dsm\" -na;\n";
        let (meshes, materials, warnings) = assign(&text);
        assert!(warnings.is_empty(), "{warnings:?}");
        let names: Vec<&str> = materials.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(names, ["red", "blue"]);
        let whole: Vec<_> = meshes[0].materials.iter().map(|b| b.whole).collect();
        assert_eq!(
            whole,
            vec![Some(materials[0].engine), Some(materials[1].engine)]
        );
    }

    #[test]
    fn face_lists() {
        let list = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(
            parse_faces(
                &list(&["f[1]", "f[3:5]", "vtx[0]", "f[9]"]),
                &[0, 1, 2, 3, 4, 5]
            ),
            (vec![1, 3, 4, 5], 1)
        );
        assert_eq!(
            parse_faces(&list(&["f[*]"]), &[0, 1, 2]),
            (vec![0, 1, 2], 0)
        );
    }
}
