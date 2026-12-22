//! The model (hierarchy, meshes, materials, skeletons) as a USD [`Layer`].
//!
//! - Each transform becomes an `Xform` with one `xformOp:transform` matrix
//!   (its local matrix). Only transforms with a mesh or a joint somewhere
//!   below them are written.
//! - Each root joint and the joints below it become one `Skeleton` in the
//!   root joint's place. The common parent of a skeleton and its skinned
//!   meshes becomes a `SkelRoot`, or a new top `SkelRoot` holds them when
//!   they share no parent (ADR 0020).
//! - Each mesh becomes a `Mesh` prim under its transform. A mesh instanced
//!   under several transforms is written under each of them.
//! - Materials become `Material` prims in a `Looks` scope: under the root
//!   prim when there is one, at the top otherwise (ADR 0018). A mesh binds
//!   its material with `material:binding`; materials of some faces go on
//!   `GeomSubset`s (family `materialBind`).
//! - Baked animation (ADR 0005): an animated transform gets time samples on
//!   its `xformOp:transform`; a skeleton with animated joints gets a
//!   `SkelAnimation` child, bound with `skel:animationSource`. Values that do
//!   not change are written once, without time samples.
//! - Prim names are made valid and unique among siblings (ADR 0015).

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

use glam::{DMat3, DMat4, DQuat, DVec3};

use super::layer::{Attribute, Layer, ListOp, Metadata, Prim, Property, Relationship, Value};
use super::name::NameRegistry;
use crate::scene::graph::NodeId;
use crate::scene::model::{
    Animation, Hierarchy, Joint, Material, MaterialBinding, Mesh, Skeleton, Skin, Surface, Texture,
    Transform, TransformKind, Units, UvTransform, usd_rows,
};

/// Name of the scope that holds the materials.
const LOOKS: &str = "Looks";

/// Name of the `SkelRoot` made when a skeleton and its meshes share no
/// parent (ADR 0020).
const SKEL_ROOT: &str = "SkelRoot";

/// What the prim builders look up.
struct Context<'a> {
    meshes: HashMap<NodeId, &'a Mesh>,
    /// shadingEngine -> path of its `Material` prim.
    material_paths: HashMap<NodeId, String>,
    material_names: HashMap<NodeId, String>,
    /// Root joint -> its skeleton.
    skeletons: HashMap<NodeId, &'a Skeleton>,
    /// Transforms written as `SkelRoot` (none inside another).
    skel_roots: HashSet<NodeId>,
    /// Root joint -> path of its `Skeleton` prim, filled while the prims
    /// are built.
    skeleton_paths: RefCell<HashMap<NodeId, String>>,
    animation: &'a Animation,
}

/// A prim at the top of the layer.
enum Top<'a> {
    Transform(&'a Transform),
    /// A new `SkelRoot` holding root transforms whose skeleton and meshes
    /// share no parent (ADR 0020).
    SkelRoot(Vec<&'a Transform>),
}

/// Builds the layer for `hierarchy`, `meshes`, the `materials` they use and
/// the `skeletons`. The layer metadata (units, up axis) is set with
/// [`set_units`].
pub fn scene_layer(
    hierarchy: &Hierarchy,
    meshes: &[Mesh],
    materials: &[Material],
    skeletons: &[Skeleton],
    animation: &Animation,
) -> Layer {
    let mut ctx = Context {
        meshes: meshes.iter().map(|m| (m.node, m)).collect(),
        material_paths: HashMap::new(),
        material_names: HashMap::new(),
        skeletons: skeletons.iter().map(|s| (s.root, s)).collect(),
        skel_roots: HashSet::new(),
        skeleton_paths: RefCell::new(HashMap::new()),
        animation,
    };
    let roots: Vec<&Transform> = hierarchy
        .roots
        .iter()
        .filter(|t| has_content(t, &ctx))
        .collect();

    // Roots holding a skeleton (or its meshes) that has no common parent
    // go into one new SkelRoot, in place of the first of them.
    let wrapped: HashSet<NodeId> = skeletons
        .iter()
        .filter(|s| s.skel_root.is_none())
        .flat_map(|s| std::iter::once(s.root).chain(s.skinned.iter().copied()))
        .filter_map(|node| roots.iter().find(|t| contains(t, node)).map(|t| t.node))
        .collect();
    let mut tops: Vec<Top> = Vec::new();
    for &t in &roots {
        if !wrapped.contains(&t.node) {
            tops.push(Top::Transform(t));
            continue;
        }
        match tops.iter_mut().find_map(|top| match top {
            Top::SkelRoot(ts) => Some(ts),
            Top::Transform(_) => None,
        }) {
            Some(ts) => ts.push(t),
            None => tops.push(Top::SkelRoot(vec![t])),
        }
    }
    let candidates: HashSet<NodeId> = skeletons.iter().filter_map(|s| s.skel_root).collect();
    for top in &tops {
        match top {
            Top::Transform(t) => mark_skel_roots(t, &candidates, false, &mut ctx.skel_roots),
            Top::SkelRoot(ts) => {
                for t in ts {
                    mark_skel_roots(t, &candidates, true, &mut ctx.skel_roots);
                }
            }
        }
    }

    // Names of the top prims, and where the materials go.
    let mut names = NameRegistry::new();
    let single_root = tops.len() == 1;
    let top_looks = (!single_root && !materials.is_empty()).then(|| names.unique(LOOKS));
    let top_names: Vec<String> = tops
        .iter()
        .map(|top| match top {
            Top::Transform(t) => names.unique(&t.name),
            Top::SkelRoot(_) => names.unique(SKEL_ROOT),
        })
        .collect();
    let looks_path = match &top_looks {
        Some(name) => format!("/{name}"),
        None => format!("/{}/{LOOKS}", top_names.first().map_or("", String::as_str)),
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

    let reserve = (single_root && !materials.is_empty()).then_some(LOOKS);
    let mut root_prims: Vec<Prim> = tops
        .iter()
        .zip(top_names)
        .map(|(top, name)| match top {
            Top::Transform(t) => transform_prim(t, name, &ctx, reserve, "", true),
            Top::SkelRoot(ts) => {
                let mut child_names = NameRegistry::new();
                if let Some(reserved) = reserve {
                    child_names.unique(reserved);
                }
                let path = format!("/{name}");
                let mut prim = Prim::new("SkelRoot", name);
                prim.children = ts
                    .iter()
                    .map(|t| {
                        transform_prim(t, child_names.unique(&t.name), &ctx, None, &path, true)
                    })
                    .collect();
                prim
            }
        })
        .collect();
    let skeleton_paths = ctx.skeleton_paths.take();
    for prim in &mut root_prims {
        resolve_skeleton_targets(prim, &skeleton_paths);
    }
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
        start_time_code: animation.frames.first().copied(),
        end_time_code: animation.frames.last().copied(),
        ..Layer::default()
    }
}

/// `attribute` with `values` (one per frame of `frames`): a default value
/// when they are all the same (or there is just one), else time samples.
fn sampled<T: PartialEq>(
    mut attribute: Attribute,
    frames: &[f64],
    values: Vec<T>,
    to_value: impl Fn(&T) -> Value,
) -> Attribute {
    match values.as_slice() {
        [] => {}
        [first, rest @ ..] if rest.iter().all(|v| v == first) => {
            attribute.value = Some(to_value(first));
        }
        _ => {
            attribute.time_samples = frames
                .iter()
                .zip(&values)
                .map(|(&frame, v)| (frame, to_value(v)))
                .collect();
        }
    }
    attribute
}

/// `v` in single precision, with rounding noise such as `cos(90°)` (6e-17)
/// written as 0.
fn tidy(v: f64) -> f32 {
    if v.abs() < 1e-12 { 0.0 } else { v as f32 }
}

/// `m` as scale, rotation and translation. An axis with a scale of 0 (a joint
/// hidden by its scale) has no direction; the rotation then follows from the
/// other axes, and is the identity without any.
fn decompose(m: &DMat4) -> (DVec3, DQuat, DVec3) {
    let axes = [m.x_axis, m.y_axis, m.z_axis].map(|a| a.truncate());
    let unit = axes.map(DVec3::try_normalize);
    if unit.iter().all(Option::is_some) {
        return m.to_scale_rotation_translation();
    }
    let scale = DVec3::from_array(axes.map(DVec3::length));
    let (x, y, z) = match unit {
        [None, Some(y), Some(z)] => (y.cross(z), y, z),
        [Some(x), None, Some(z)] => (x, z.cross(x), z),
        [Some(x), Some(y), None] => (x, y, x.cross(y)),
        [Some(x), None, None] => {
            let y = x.any_orthonormal_vector();
            (x, y, x.cross(y))
        }
        [None, Some(y), None] => {
            let z = y.any_orthonormal_vector();
            (y.cross(z), y, z)
        }
        [None, None, Some(z)] => {
            let x = z.any_orthonormal_vector();
            (x, z.cross(x), z)
        }
        _ => (DVec3::X, DVec3::Y, DVec3::Z),
    };
    let rotation = DQuat::from_mat3(&DMat3::from_cols(x, y, z));
    (scale, rotation, m.w_axis.truncate())
}

/// Name of the `SkelAnimation` prim under an animated `Skeleton`.
const SKEL_ANIMATION: &str = "Animation";

/// The `SkelAnimation` of `skeleton` (joint `tokens`) when one of its joints
/// is animated: each joint's local matrix per frame (the rest matrix for
/// joints without animation), split into translation, rotation and scale.
fn skel_animation(skeleton: &Skeleton, tokens: &[String], ctx: &Context) -> Option<Prim> {
    let animation = ctx.animation;
    if !skeleton
        .joints
        .iter()
        .any(|j| animation.locals.contains_key(&j.node))
    {
        return None;
    }
    let mut translations = Vec::with_capacity(animation.frames.len());
    let mut rotations = Vec::with_capacity(animation.frames.len());
    let mut scales = Vec::with_capacity(animation.frames.len());
    for f in 0..animation.frames.len() {
        let mut t = Vec::with_capacity(skeleton.joints.len());
        let mut r = Vec::with_capacity(skeleton.joints.len());
        let mut s = Vec::with_capacity(skeleton.joints.len());
        for joint in &skeleton.joints {
            let local = animation
                .locals
                .get(&joint.node)
                .map_or(joint.rest, |m| m[f]);
            let (scale, rotation, translation) = decompose(&local);
            t.push(translation.to_array().map(tidy));
            let q = rotation.normalize();
            r.push([q.w, q.x, q.y, q.z].map(tidy));
            s.push(scale.to_array().map(tidy));
        }
        translations.push(t);
        rotations.push(r);
        scales.push(s);
    }
    let frames = &animation.frames;
    Some(
        Prim::new("SkelAnimation", SKEL_ANIMATION)
            .with_attribute(
                Attribute::new("joints", "token[]", Value::TokenArray(tokens.to_vec())).uniform(),
            )
            .with_attribute(sampled(
                Attribute::declare("translations", "float3[]"),
                frames,
                translations,
                |v| Value::Float3Array(v.clone()),
            ))
            .with_attribute(sampled(
                Attribute::declare("rotations", "quatf[]"),
                frames,
                rotations,
                |v| Value::Float4Array(v.clone()),
            ))
            .with_attribute(sampled(
                Attribute::declare("scales", "half3[]"),
                frames,
                scales,
                |v| Value::Float3Array(v.clone()),
            )),
    )
}

/// Adds the transforms of `candidates` at or below `t` that are not inside
/// another one (`inside`: `t` is already in a SkelRoot) to `out`. UsdSkel
/// does not nest SkelRoots.
fn mark_skel_roots(
    t: &Transform,
    candidates: &HashSet<NodeId>,
    inside: bool,
    out: &mut HashSet<NodeId>,
) {
    let is_candidate = candidates.contains(&t.node);
    if is_candidate && !inside {
        out.insert(t.node);
    }
    for child in &t.children {
        mark_skel_roots(child, candidates, inside || is_candidate, out);
    }
}

/// Whether the transform or shape `node` is `t` or below it.
fn contains(t: &Transform, node: NodeId) -> bool {
    t.node == node || t.shapes.contains(&node) || t.children.iter().any(|c| contains(c, node))
}

/// Sets the layer metadata for `units`: `metersPerUnit`, `upAxis`, and
/// `timeCodesPerSecond` = `framesPerSecond` (one time code per Maya frame).
pub fn set_units(layer: &mut Layer, units: &Units) {
    layer.meters_per_unit = Some(units.meters_per_unit);
    layer.up_axis = Some(units.up_axis.token().to_string());
    layer.time_codes_per_second = Some(units.frames_per_second);
    layer.frames_per_second = Some(units.frames_per_second);
}

/// Whether `t` is written: it is a joint, or has a mesh or a joint below it.
/// Without skeletons (`--no-skin`) joints are transforms like any other.
fn has_content(t: &Transform, ctx: &Context) -> bool {
    (t.kind == TransformKind::Joint && !ctx.skeletons.is_empty())
        || t.shapes.iter().any(|id| ctx.meshes.contains_key(id))
        || t.children.iter().any(|c| has_content(c, ctx))
}

/// The `Xform` (or `SkelRoot`, or `Skeleton` for a root joint) for `t`,
/// which must have content ([`has_content`]). `reserve` is a child name to
/// keep free (for the `Looks` scope).
fn transform_prim(
    t: &Transform,
    name: String,
    ctx: &Context,
    reserve: Option<&str>,
    parent_path: &str,
    animate: bool,
) -> Prim {
    let path = format!("{parent_path}/{name}");
    if let Some(skeleton) = ctx.skeletons.get(&t.node) {
        ctx.skeleton_paths
            .borrow_mut()
            .insert(skeleton.root, path.clone());
        return skeleton_prim(t, name, &path, skeleton, ctx);
    }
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
            .filter(|c| has_content(c, ctx))
            .map(|c| transform_prim(c, child_names.unique(&c.name), ctx, None, &path, true)),
    );

    let mut op_order = vec!["xformOp:transform".to_string()];
    if !t.inherits_transform {
        op_order.insert(0, "!resetXformStack!".into());
    }
    let prim_type = if ctx.skel_roots.contains(&t.node) {
        "SkelRoot"
    } else {
        "Xform"
    };
    let samples = ctx.animation.locals.get(&t.node).filter(|_| animate);
    let mut prim = Prim::new(prim_type, name).with_attribute(sampled(
        Attribute::declare("xformOp:transform", "matrix4d"),
        &ctx.animation.frames,
        samples.map_or_else(|| vec![t.local], Clone::clone),
        |m| Value::Matrix4d(usd_rows(m)),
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

/// The `Skeleton` for the root joint `t` (ADR 0020). It takes the root
/// joint's place, so it has no transform of its own; the joints'
/// `restTransforms` start from the root joint's local matrix.
fn skeleton_prim(
    t: &Transform,
    name: String,
    path: &str,
    skeleton: &Skeleton,
    ctx: &Context,
) -> Prim {
    // Joint paths: sanitized names, unique among the joint's siblings.
    let mut registries: HashMap<Option<usize>, NameRegistry> = HashMap::new();
    let mut tokens: Vec<String> = Vec::with_capacity(skeleton.joints.len());
    for joint in &skeleton.joints {
        let own = registries
            .entry(joint.parent)
            .or_default()
            .unique(&joint.name);
        let token = match joint.parent {
            Some(p) => format!("{}/{own}", tokens[p]),
            None => own,
        };
        tokens.push(token);
    }
    let matrices = |f: fn(&Joint) -> DMat4| {
        Value::Matrix4dArray(skeleton.joints.iter().map(|j| usd_rows(&f(j))).collect())
    };
    let animation = skel_animation(skeleton, &tokens, ctx);
    let mut prim = Prim::new("Skeleton", name)
        .with_attribute(Attribute::new("joints", "token[]", Value::TokenArray(tokens)).uniform())
        .with_attribute(
            Attribute::new("bindTransforms", "matrix4d[]", matrices(|j| j.bind)).uniform(),
        )
        .with_attribute(
            Attribute::new("restTransforms", "matrix4d[]", matrices(|j| j.rest)).uniform(),
        );
    if !t.inherits_transform {
        prim = prim.with_attribute(
            Attribute::new(
                "xformOpOrder",
                "token[]",
                Value::TokenArray(vec!["!resetXformStack!".into()]),
            )
            .uniform(),
        );
    }

    // Transforms under joints, placed where they are now relative to the
    // skeleton's space (they do not follow the joints).
    let mut child_names = NameRegistry::new();
    if let Some(animation) = animation {
        let anim_path = format!("{path}/{}", child_names.unique(SKEL_ANIMATION));
        prim = with_api_schema(prim, "SkelBindingAPI")
            .with_relationship(Relationship::new("skel:animationSource", anim_path));
        prim.children.push(animation);
    }
    // Each joint with its matrix, and whether that is relative to the skeleton
    // (else to the world, below a joint that does not inherit).
    let mut stack = vec![(t, t.local, true)];
    while let Some((joint, matrix, relative)) = stack.pop() {
        for child in &joint.children {
            let (local, relative) = if child.inherits_transform {
                (matrix * child.local, relative)
            } else {
                (child.local, false)
            };
            if child.kind == TransformKind::Joint {
                stack.push((child, local, relative));
            } else if has_content(child, ctx) {
                let placed = Transform {
                    local,
                    inherits_transform: relative,
                    ..child.clone()
                };
                prim.children.push(transform_prim(
                    &placed,
                    child_names.unique(&child.name),
                    ctx,
                    None,
                    path,
                    false,
                ));
            }
        }
    }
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

/// Adds `schema` to the prim's `prepend apiSchemas`.
fn with_api_schema(mut prim: Prim, schema: &str) -> Prim {
    let existing = prim
        .metadata
        .iter_mut()
        .find(|m| m.key == "apiSchemas" && m.op == Some(ListOp::Prepend));
    match existing {
        Some(Metadata {
            value: Value::TokenArray(schemas),
            ..
        }) => {
            schemas.push(schema.to_string());
            prim
        }
        _ => prim.with_metadata(Metadata::prepend(
            "apiSchemas",
            Value::TokenArray(vec![schema.to_string()]),
        )),
    }
}

/// Stands for the path of the skeleton of root joint `root` until the
/// prims are built ([`resolve_skeleton_targets`]).
fn skeleton_placeholder(root: NodeId) -> String {
    format!("<skeleton of {root:?}>")
}

/// Replaces the [`skeleton_placeholder`]s in `prim` and below with the
/// skeletons' paths.
fn resolve_skeleton_targets(prim: &mut Prim, paths: &HashMap<NodeId, String>) {
    let paths: HashMap<String, &str> = paths
        .iter()
        .map(|(root, path)| (skeleton_placeholder(*root), path.as_str()))
        .collect();
    resolve_targets(prim, &paths);
}

fn resolve_targets(prim: &mut Prim, paths: &HashMap<String, &str>) {
    let relationships = prim.properties.iter_mut().filter_map(|p| match p {
        Property::Relationship(r) => Some(r),
        Property::Attribute(_) => None,
    });
    for relationship in relationships {
        for target in &mut relationship.targets {
            if let Some(path) = paths.get(target) {
                *target = path.to_string();
            }
        }
    }
    for child in &mut prim.children {
        resolve_targets(child, paths);
    }
}

/// UsdSkel's `SkelBindingAPI` on a skinned mesh: the skeleton, the joint
/// influences of each point and the mesh's world matrix at bind time.
fn bind_skin(prim: Prim, skin: &Skin) -> Prim {
    let primvar = |name: &str, type_name: &str, value: Value| {
        Attribute::new(format!("primvars:skel:{name}"), type_name, value)
            .with_metadata(Metadata::new(
                "elementSize",
                Value::Int(skin.element_size as i64),
            ))
            .interpolation("vertex")
    };
    with_api_schema(prim, "SkelBindingAPI")
        .with_attribute(Attribute::new(
            "primvars:skel:geomBindTransform",
            "matrix4d",
            Value::Matrix4d(usd_rows(&skin.geom_bind)),
        ))
        .with_attribute(primvar(
            "jointIndices",
            "int[]",
            Value::IntArray(skin.joint_indices.iter().map(|&j| i64::from(j)).collect()),
        ))
        .with_attribute(primvar(
            "jointWeights",
            "float[]",
            Value::FloatArray(skin.joint_weights.iter().map(|&w| w as f32).collect()),
        ))
        .with_relationship(Relationship::new(
            "skel:skeleton",
            skeleton_placeholder(skin.skeleton),
        ))
}

/// Adds `MaterialBindingAPI` and `material:binding` to `prim`.
fn bind(prim: Prim, path: &str) -> Prim {
    with_api_schema(prim, "MaterialBindingAPI")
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
    if let Some(skin) = &mesh.skin {
        prim = bind_skin(prim, skin);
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
        to_usda(&scene_layer(
            &h,
            &meshes,
            &materials,
            &[],
            &Default::default(),
        ))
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
        let layer = scene_layer(&h, &meshes, &[], &[], &Default::default());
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
