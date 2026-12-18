//! File textures connected to a surface shader (#15).
//!
//! A `file` node connected to a shader input becomes a UsdUVTexture read by
//! that UsdPreviewSurface input:
//!
//! - `file.outColor` feeds color inputs; `outColorR/G/B` and `outAlpha` feed
//!   single-channel inputs. The file node's `colorGain` / `colorOffset`
//!   (`alphaGain` / `alphaOffset`) and the shader's weight for the input (a
//!   lambert's `diffuse`, a standardSurface's `base`) become the texture's
//!   `scale` and `bias`.
//! - The place2dTexture feeding `file.uvCoord` gives the wrap modes and a
//!   UsdTransform2d (`repeatUV`, `offset`, `rotateUV`).
//! - A tangent-space normal map is `file` -> `bump2d.bumpValue` with
//!   `bumpInterp` 1, connected to `normalCamera`. Height bumps cannot be
//!   expressed with UsdPreviewSurface and are skipped with a warning.
//!
//! Anything else connected to these inputs (ramps, layered textures, ...) is
//! skipped with a warning; the input keeps its unconnected value. The table
//! is in docs/architecture.md.

use crate::scene::attr::{AttrData, AttrPath};
use crate::scene::graph::{Node, NodeGraph, NodeId};
use crate::scene::model::{ColorSpace, SurfaceTextures, Texture, TextureOutput, UvTransform, Wrap};

use super::dag::numbers;
use super::shading::float_attr;

/// What a shader input becomes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Target {
    DiffuseColor,
    EmissiveColor,
    SpecularColor,
    Metallic,
    Roughness,
    Opacity,
}

impl Target {
    fn is_color(self) -> bool {
        matches!(
            self,
            Self::DiffuseColor | Self::EmissiveColor | Self::SpecularColor
        )
    }
}

/// One shader input that may read a texture.
struct Slot {
    /// Short name first, then long names.
    attrs: &'static [&'static str],
    target: Target,
    /// The shader's weight for this input, multiplied into the texture.
    weight: f64,
    /// The input is a transparency: opacity is `1 - value`.
    transparency: bool,
}

/// Which output of the file node is connected.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Source {
    Color,
    Channel(usize),
    Alpha,
    /// `outTransparency`: `1 - alpha`.
    Transparency,
}

const NORMAL: &[&str] = &["n", "normalCamera"];

/// The textures connected to `shader`'s inputs. Problems go to `warnings`
/// prefixed with the material `name`.
pub fn surface_textures(
    graph: &NodeGraph,
    shader: NodeId,
    name: &str,
    warnings: &mut Vec<String>,
) -> SurfaceTextures {
    let node = graph.node(shader);
    let mut textures = SurfaceTextures::default();
    for slot in slots(node) {
        let Some((source_node, source_attr, attr)) = connected(graph, shader, slot.attrs) else {
            continue;
        };
        let source_type = graph.node(source_node).node_type.as_str();
        if source_type != "file" {
            warnings.push(format!(
                "material {name}: {attr} reads {source_type} {}; only file textures are supported",
                graph.node(source_node).name
            ));
            continue;
        }
        let Some(texture) = slot_texture(graph, source_node, &source_attr, &slot, name, warnings)
        else {
            continue;
        };
        let place = match slot.target {
            Target::DiffuseColor => &mut textures.diffuse_color,
            Target::EmissiveColor => &mut textures.emissive_color,
            Target::SpecularColor => &mut textures.specular_color,
            Target::Metallic => &mut textures.metallic,
            Target::Roughness => &mut textures.roughness,
            Target::Opacity => &mut textures.opacity,
        };
        *place = Some(texture);
    }
    textures.normal = normal_map(graph, shader, name, warnings);
    textures
}

/// The inputs of the shader types that [`super::shading::surface`] converts.
fn slots(node: &Node) -> Vec<Slot> {
    let slot = |attrs, target, weight| Slot {
        attrs,
        target,
        weight,
        transparency: false,
    };
    match node.node_type.as_str() {
        t @ ("lambert" | "blinn" | "phong") => {
            let mut slots = vec![
                slot(
                    &["c", "color"],
                    Target::DiffuseColor,
                    float_attr(node, &["dc", "diffuse"], 0.8),
                ),
                slot(&["ic", "incandescence"], Target::EmissiveColor, 1.0),
                Slot {
                    transparency: true,
                    ..slot(&["it", "transparency"], Target::Opacity, 1.0)
                },
            ];
            if t != "lambert" {
                slots.push(slot(&["sc", "specularColor"], Target::SpecularColor, 1.0));
            }
            if t == "blinn" {
                slots.push(slot(&["ec", "eccentricity"], Target::Roughness, 1.0));
            }
            slots
        }
        t @ ("standardSurface" | "aiStandardSurface") => {
            let base_default = if t == "standardSurface" { 1.0 } else { 0.8 };
            vec![
                slot(
                    &["bc", "baseColor", "base_color"],
                    Target::DiffuseColor,
                    float_attr(node, &["b", "base"], base_default),
                ),
                slot(
                    &["ec", "emissionColor", "emission_color"],
                    Target::EmissiveColor,
                    float_attr(node, &["e", "emission"], 0.0),
                ),
                slot(&["m", "metalness"], Target::Metallic, 1.0),
                slot(
                    &["sr", "specularRoughness", "specular_roughness"],
                    Target::Roughness,
                    1.0,
                ),
                slot(&["op", "opacity"], Target::Opacity, 1.0),
            ]
        }
        _ => Vec::new(),
    }
}

/// The node and attribute connected to the first of `attrs` on `node` that
/// has an incoming connection, and the name of that input.
fn connected(
    graph: &NodeGraph,
    node: NodeId,
    attrs: &[&'static str],
) -> Option<(NodeId, AttrPath, &'static str)> {
    attrs.iter().find_map(|&attr| {
        let path = AttrPath::parse(attr).expect("valid path");
        graph
            .inputs(node, &path)
            .find(|c| c.destination.attr.segments.len() == 1)
            .map(|c| (c.source.node, c.source.attr.clone(), attr))
    })
}

fn source_kind(attr: &AttrPath) -> Option<Source> {
    let [segment] = attr.segments.as_slice() else {
        return None;
    };
    Some(match segment.name.as_str() {
        "oc" | "outColor" => Source::Color,
        "ocr" | "outColorR" => Source::Channel(0),
        "ocg" | "outColorG" => Source::Channel(1),
        "ocb" | "outColorB" => Source::Channel(2),
        "oa" | "outAlpha" => Source::Alpha,
        "ot" | "outTransparency" | "otr" | "outTransparencyR" => Source::Transparency,
        _ => return None,
    })
}

/// The texture for `slot`, read from the file node `file`'s `attr`.
fn slot_texture(
    graph: &NodeGraph,
    file: NodeId,
    attr: &AttrPath,
    slot: &Slot,
    name: &str,
    warnings: &mut Vec<String>,
) -> Option<Texture> {
    let file_node = graph.node(file);
    let source = source_kind(attr);
    let output = match (source, slot.target.is_color()) {
        (Some(Source::Color), true) => TextureOutput::Rgb,
        (Some(Source::Color | Source::Channel(0)), false) => TextureOutput::R,
        (Some(Source::Channel(1)), false) => TextureOutput::G,
        (Some(Source::Channel(2)), false) => TextureOutput::B,
        (Some(Source::Alpha | Source::Transparency), false) => TextureOutput::A,
        _ => {
            warnings.push(format!(
                "material {name}: {}.{attr} cannot feed {}; skipped",
                file_node.name, slot.attrs[0]
            ));
            return None;
        }
    };
    let mut texture = file_texture(graph, file, output, name, warnings)?;
    let gain = color(file_node, &["cg", "colorGain"], ["cgr", "cgg", "cgb"], 1.0);
    let offset = color(
        file_node,
        &["co", "colorOffset"],
        ["cor", "cog", "cob"],
        0.0,
    );
    let alpha_gain = float_attr(file_node, &["ag", "alphaGain"], 1.0);
    let alpha_offset = float_attr(file_node, &["ao", "alphaOffset"], 0.0);
    let mut scale = [gain[0], gain[1], gain[2], alpha_gain].map(|v| v * slot.weight);
    let mut bias = [offset[0], offset[1], offset[2], alpha_offset].map(|v| v * slot.weight);
    // outTransparency is 1 - alpha; a transparency input means 1 - opacity.
    if slot.transparency != (source == Some(Source::Transparency)) {
        scale = scale.map(|v| -v);
        bias = bias.map(|v| 1.0 - v);
    }
    texture.scale = scale;
    texture.bias = bias;
    Some(texture)
}

/// `normalCamera` fed by a bump2d node in tangent-space normal mode.
fn normal_map(
    graph: &NodeGraph,
    shader: NodeId,
    name: &str,
    warnings: &mut Vec<String>,
) -> Option<Texture> {
    let (bump, _, attr) = connected(graph, shader, NORMAL)?;
    let bump_node = graph.node(bump);
    if bump_node.node_type != "bump2d" {
        warnings.push(format!(
            "material {name}: {attr} reads {} {}; only bump2d normal maps are supported",
            bump_node.node_type, bump_node.name
        ));
        return None;
    }
    let interp = float_attr(bump_node, &["bi", "bumpInterp"], 0.0);
    if interp != 1.0 {
        let kind = if interp == 0.0 {
            "bump (height) maps"
        } else {
            "object-space normal maps"
        };
        warnings.push(format!(
            "material {name}: {} uses {kind}, which UsdPreviewSurface cannot express; skipped",
            bump_node.name
        ));
        return None;
    }
    let (file, _, _) = connected(graph, bump, &["bv", "bumpValue"])?;
    let file_node = graph.node(file);
    if file_node.node_type != "file" {
        warnings.push(format!(
            "material {name}: {} reads {} {}; only file textures are supported",
            bump_node.name, file_node.node_type, file_node.name
        ));
        return None;
    }
    let mut texture = file_texture(graph, file, TextureOutput::Rgb, name, warnings)?;
    // [0, 1] texels to [-1, 1] vectors.
    texture.color_space = ColorSpace::Raw;
    texture.scale = [2.0, 2.0, 2.0, 1.0];
    texture.bias = [-1.0, -1.0, -1.0, 0.0];
    Some(texture)
}

/// The file node `file` with its place2dTexture, unscaled.
fn file_texture(
    graph: &NodeGraph,
    file: NodeId,
    output: TextureOutput,
    name: &str,
    warnings: &mut Vec<String>,
) -> Option<Texture> {
    let node = graph.node(file);
    let path = string_attr(node, &["ftn", "fileTextureName"]).unwrap_or_default();
    if path.is_empty() {
        warnings.push(format!(
            "material {name}: file node {} has no file name; skipped",
            node.name
        ));
        return None;
    }
    if float_attr(node, &["uvt", "uvTilingMode"], 0.0) != 0.0 {
        warnings.push(format!(
            "material {name}: file node {} uses UV tiling (UDIM), which is not supported; using the file name as is",
            node.name
        ));
    }
    let (wrap, transform) = match connected(graph, file, &["uv", "uvCoord"]) {
        Some((place, _, _)) if graph.node(place).node_type == "place2dTexture" => {
            placement(graph, place, name, warnings)
        }
        _ => ([Wrap::Repeat; 2], None),
    };
    Some(Texture {
        name: node.name.clone(),
        file: path.to_string(),
        asset: path.replace('\\', "/"),
        color_space: color_space(string_attr(node, &["cs", "colorSpace"])),
        output,
        scale: [1.0; 4],
        bias: [0.0; 4],
        wrap,
        transform,
    })
}

/// Maya's color space name as a UsdUVTexture `sourceColorSpace`.
fn color_space(name: Option<&str>) -> ColorSpace {
    let Some(name) = name else {
        return ColorSpace::Auto;
    };
    let name = name.to_ascii_lowercase();
    if ["raw", "linear", "acescg", "aces2065"]
        .iter()
        .any(|k| name.contains(k))
    {
        ColorSpace::Raw
    } else if name.contains("srgb") || name.contains("gamma") {
        ColorSpace::Srgb
    } else {
        ColorSpace::Auto
    }
}

/// Wrap modes and the UV transform of a place2dTexture node.
fn placement(
    graph: &NodeGraph,
    place: NodeId,
    name: &str,
    warnings: &mut Vec<String>,
) -> ([Wrap; 2], Option<UvTransform>) {
    let node = graph.node(place);
    let flag = |names: &[&str], default: bool| float_attr(node, names, f64::from(default)) != 0.0;
    let wrap = |wrap: bool, mirror: bool| match (wrap, mirror) {
        (false, _) => Wrap::Clamp,
        (true, true) => Wrap::Mirror,
        (true, false) => Wrap::Repeat,
    };
    let wraps = [
        wrap(
            flag(&["wu", "wrapU"], true),
            flag(&["mu", "mirrorU"], false),
        ),
        wrap(
            flag(&["wv", "wrapV"], true),
            flag(&["mv", "mirrorV"], false),
        ),
    ];

    let coverage = vec2(node, &["c", "coverage"], ["cu", "cv"], 1.0);
    let frame = vec2(node, &["tf", "translateFrame"], ["tfu", "tfv"], 0.0);
    let rotate_frame = float_attr(node, &["rf", "rotateFrame"], 0.0);
    if coverage != [1.0; 2] || frame != [0.0; 2] || rotate_frame != 0.0 {
        warnings.push(format!(
            "material {name}: {} sets coverage, translateFrame or rotateFrame, which are not applied",
            node.name
        ));
    }

    let repeat = vec2(node, &["re", "repeatUV"], ["reu", "rev"], 1.0);
    let offset = vec2(node, &["of", "offset"], ["ofu", "ofv"], 0.0);
    let degrees_per_unit = match graph.info.angle_unit.as_deref() {
        Some("radian" | "rad") => 1f64.to_degrees(),
        _ => 1.0,
    };
    let rotation = float_attr(node, &["ro", "rotateUV"], 0.0) * degrees_per_unit;
    if repeat == [1.0; 2] && offset == [0.0; 2] && rotation == 0.0 {
        return (wraps, None);
    }
    // Maya repeats and offsets the UVs, then turns them about the tile's
    // center: R * (repeat * uv + offset - c) + c with c = (0.5, 0.5).
    let (sin, cos) = rotation.to_radians().sin_cos();
    let d = [offset[0] - 0.5, offset[1] - 0.5];
    let translation = [cos * d[0] - sin * d[1] + 0.5, sin * d[0] + cos * d[1] + 0.5];
    (
        wraps,
        Some(UvTransform {
            scale: repeat,
            rotation,
            translation,
        }),
    )
}

/// The last string set on the first of `names` that is set.
fn string_attr<'a>(node: &'a Node, names: &[&str]) -> Option<&'a str> {
    names.iter().find_map(|name| {
        node.attrs.iter().rev().find_map(|e| match &e.data {
            AttrData::String(s) if is_plain(&e.path, name) => Some(s.as_str()),
            _ => None,
        })
    })
}

/// A 2-component attribute from its compound (`.re`) or children (`.reu`).
fn vec2(node: &Node, compounds: &[&str], children: [&str; 2], default: f64) -> [f64; 2] {
    let mut value = [default; 2];
    for entry in &node.attrs {
        let Some(numbers) = numbers(&entry.data) else {
            continue;
        };
        if compounds.iter().any(|c| is_plain(&entry.path, c)) {
            if let [u, v, ..] = numbers[..] {
                value = [u, v];
            }
        } else if let Some(i) = children.iter().position(|c| is_plain(&entry.path, c)) {
            if let Some(&x) = numbers.first() {
                value[i] = x;
            }
        }
    }
    value
}

/// A 3-component color from its compound (`.cg`) or children (`.cgr`).
fn color(node: &Node, compounds: &[&str], children: [&str; 3], default: f64) -> [f64; 3] {
    let mut value = [default; 3];
    for entry in &node.attrs {
        let Some(numbers) = numbers(&entry.data) else {
            continue;
        };
        if compounds.iter().any(|c| is_plain(&entry.path, c)) {
            if let [r, g, b, ..] = numbers[..] {
                value = [r, g, b];
            }
        } else if let Some(i) = children.iter().position(|c| is_plain(&entry.path, c)) {
            if let Some(&x) = numbers.first() {
                value[i] = x;
            }
        }
    }
    value
}

fn is_plain(path: &AttrPath, name: &str) -> bool {
    matches!(path.segments.as_slice(), [s] if s.name == name && s.index.is_none())
}
