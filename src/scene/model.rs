//! The DCC-independent model built from the node graph by `build/`, and
//! written by `usd/` (docs/architecture.md).
//!
//! Matrices are `glam::DMat4` in glam's convention (column vectors,
//! `world = parent * local`). [`usd_rows`] turns one into USD's row-major,
//! row-vector layout.

use std::collections::HashMap;

use glam::{DMat4, DVec3};

use super::graph::NodeId;

/// The transform hierarchy (DAG) of a scene.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Hierarchy {
    pub roots: Vec<Transform>,
}

impl Hierarchy {
    /// All transforms, depth first (parents before children).
    pub fn iter(&self) -> impl Iterator<Item = &Transform> {
        let mut stack: Vec<&Transform> = self.roots.iter().rev().collect();
        std::iter::from_fn(move || {
            let t = stack.pop()?;
            stack.extend(t.children.iter().rev());
            Some(t)
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransformKind {
    Transform,
    Joint,
}

/// A transform (or joint) and what lives under it. An instanced node
/// appears once under each of its parents.
#[derive(Debug, Clone, PartialEq)]
pub struct Transform {
    pub node: NodeId,
    /// The node's own name, e.g. `pCube1`.
    pub name: String,
    /// The DAG path of this occurrence, e.g. `|group1|pCube1`.
    pub path: String,
    pub kind: TransformKind,
    /// Relative to the parent transform.
    pub local: DMat4,
    /// Relative to the world (the parent's world times `local`, or `local`
    /// itself when `inheritsTransform` is off).
    pub world: DMat4,
    /// `visibility`
    pub visible: bool,
    /// `inheritsTransform`. When off, `local` is relative to the world.
    pub inherits_transform: bool,
    pub children: Vec<Transform>,
    /// Shape nodes (meshes, cameras, curves, ...) directly under this
    /// transform, in file order.
    pub shapes: Vec<NodeId>,
}

/// `m` as USD writes a `matrix4d`: row-major, row vectors, translation in
/// row 3.
pub fn usd_rows(m: &DMat4) -> [[f64; 4]; 4] {
    // glam stores columns of the column-vector matrix; those are exactly the
    // rows of the transposed (row-vector) matrix that USD expects.
    m.to_cols_array_2d()
}

/// A polygon mesh, in the mesh node's own space. Faces have no holes
/// (faces with holes are triangulated).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Mesh {
    /// The mesh (shape) node.
    pub node: NodeId,
    /// The mesh node's own name, e.g. `pCube1Shape`.
    pub name: String,
    pub points: Vec<DVec3>,
    /// Number of vertices of each face.
    pub face_vertex_counts: Vec<u32>,
    /// The index of the Maya face each face comes from, in rising order. Faces with holes are split into
    /// triangles, so one Maya face can give several faces.
    pub face_sources: Vec<u32>,
    /// Point index of each face-vertex, face by face.
    pub face_vertex_indices: Vec<u32>,
    /// UV sets in the order of the mesh node's `uvSet` elements.
    pub uv_sets: Vec<UvSet>,
    /// One normal per face-vertex (face-varying).
    pub normals: Vec<DVec3>,
    pub double_sided: bool,
    /// The mesh node's `visibility`.
    pub visible: bool,
    /// The transforms the mesh node is under, in Maya's instance order:
    /// `instObjGroups[i]` belongs to the `i`-th one.
    pub parents: Vec<NodeId>,
    /// The material assignment of each instance, in the order of
    /// [`Mesh::parents`] (filled by `build::shading`).
    pub materials: Vec<MaterialBinding>,
    /// The skinCluster in the mesh's deformer chain, if any.
    pub skin_cluster: Option<NodeId>,
    /// Skin weights from the skinCluster (filled by `build::skin`).
    pub skin: Option<Skin>,
}

/// The materials (shading engines) one instance of a mesh uses.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MaterialBinding {
    /// The material of the whole mesh, and of faces in no group.
    pub whole: Option<NodeId>,
    /// Materials of groups of faces. Face indices are the [`Mesh`]'s own
    /// (after splitting faces with holes), sorted, and in one group only.
    pub face_groups: Vec<FaceGroup>,
}

/// Faces of a mesh that use one material.
#[derive(Debug, Clone, PartialEq)]
pub struct FaceGroup {
    /// The shadingEngine node.
    pub engine: NodeId,
    pub faces: Vec<u32>,
}

/// A material (Maya shadingEngine) used by the meshes.
#[derive(Debug, Clone, PartialEq)]
pub struct Material {
    /// The shadingEngine node.
    pub engine: NodeId,
    /// The surface shader's name (`lambert2`), or the shadingEngine's when
    /// it has no shader.
    pub name: String,
    /// The shader as UsdPreviewSurface inputs (#14).
    pub surface: Surface,
}

/// UsdPreviewSurface inputs. Colors are linear RGB.
#[derive(Debug, Clone, PartialEq)]
pub struct Surface {
    pub diffuse_color: [f64; 3],
    pub emissive_color: [f64; 3],
    /// `true`: `specular_color` sets the highlight (Maya's lambert, blinn,
    /// phong). `false`: `metallic` and `ior` do (standardSurface).
    pub use_specular_workflow: bool,
    pub specular_color: [f64; 3],
    pub metallic: f64,
    pub roughness: f64,
    pub ior: f64,
    pub clearcoat: f64,
    pub opacity: f64,
    /// File textures connected to the inputs (#15).
    pub textures: SurfaceTextures,
}

impl Default for Surface {
    /// The grey used for shaders that cannot be converted: Maya's default
    /// lambert color (0.5) with its diffuse weight (0.8), no highlight.
    fn default() -> Self {
        Self {
            diffuse_color: [0.4; 3],
            emissive_color: [0.0; 3],
            use_specular_workflow: true,
            specular_color: [0.0; 3],
            metallic: 0.0,
            roughness: 0.5,
            ior: 1.5,
            clearcoat: 0.0,
            opacity: 1.0,
            textures: SurfaceTextures::default(),
        }
    }
}

/// One UV set, indexed per face-vertex.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct UvSet {
    /// Maya's name, e.g. `map1`.
    pub name: String,
    pub values: Vec<[f64; 2]>,
    /// Index into `values` for each face-vertex.
    pub indices: Vec<u32>,
}

/// Scene-wide units and orientation, for the USD layer metadata.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Units {
    /// Length of one scene unit in meters (centimeters: 0.01).
    pub meters_per_unit: f64,
    /// Frames per second of the scene's time unit (film: 24).
    pub frames_per_second: f64,
    pub up_axis: UpAxis,
}

impl Default for Units {
    /// Maya's defaults: centimeters, film (24 fps), Y up.
    fn default() -> Self {
        Self {
            meters_per_unit: 0.01,
            frames_per_second: 24.0,
            up_axis: UpAxis::Y,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum UpAxis {
    #[default]
    Y,
    Z,
}

impl UpAxis {
    /// The value of USD's `upAxis` layer metadata.
    pub fn token(self) -> &'static str {
        match self {
            UpAxis::Y => "Y",
            UpAxis::Z => "Z",
        }
    }
}

/// The UsdPreviewSurface inputs that read a texture instead of their value.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SurfaceTextures {
    pub diffuse_color: Option<Texture>,
    pub emissive_color: Option<Texture>,
    pub specular_color: Option<Texture>,
    pub metallic: Option<Texture>,
    pub roughness: Option<Texture>,
    pub opacity: Option<Texture>,
    /// A tangent-space normal map.
    pub normal: Option<Texture>,
}

impl SurfaceTextures {
    /// `(UsdPreviewSurface input, texture)` for every connected input.
    pub fn iter(&self) -> impl Iterator<Item = (&'static str, &Texture)> {
        [
            ("diffuseColor", &self.diffuse_color),
            ("emissiveColor", &self.emissive_color),
            ("specularColor", &self.specular_color),
            ("metallic", &self.metallic),
            ("roughness", &self.roughness),
            ("opacity", &self.opacity),
            ("normal", &self.normal),
        ]
        .into_iter()
        .filter_map(|(input, t)| Some((input, t.as_ref()?)))
    }

    pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut Texture> {
        [
            &mut self.diffuse_color,
            &mut self.emissive_color,
            &mut self.specular_color,
            &mut self.metallic,
            &mut self.roughness,
            &mut self.opacity,
            &mut self.normal,
        ]
        .into_iter()
        .filter_map(Option::as_mut)
    }
}

/// A Maya `file` node read as a UsdUVTexture.
#[derive(Debug, Clone, PartialEq)]
pub struct Texture {
    /// The file node's name.
    pub name: String,
    /// `fileTextureName` as written in the scene.
    pub file: String,
    /// The path written to USD. The build step sets it to `file`; the
    /// converter then makes it relative to the output (ADR 0019).
    pub asset: String,
    pub color_space: ColorSpace,
    /// Which output of the texture the input reads.
    pub output: TextureOutput,
    /// `texture * scale + bias`, per RGBA channel.
    pub scale: [f64; 4],
    pub bias: [f64; 4],
    /// `(u, v)`
    pub wrap: [Wrap; 2],
    /// From the place2dTexture node, if it moves the UVs.
    pub transform: Option<UvTransform>,
}

/// UsdUVTexture `sourceColorSpace`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorSpace {
    Auto,
    Srgb,
    Raw,
}

impl ColorSpace {
    pub fn token(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Srgb => "sRGB",
            Self::Raw => "raw",
        }
    }
}

/// UsdUVTexture outputs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextureOutput {
    Rgb,
    R,
    G,
    B,
    A,
}

impl TextureOutput {
    /// `(name, USD type)`
    pub fn attribute(self) -> (&'static str, &'static str) {
        match self {
            Self::Rgb => ("rgb", "float3"),
            Self::R => ("r", "float"),
            Self::G => ("g", "float"),
            Self::B => ("b", "float"),
            Self::A => ("a", "float"),
        }
    }
}

/// UsdUVTexture `wrapS` / `wrapT`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wrap {
    Repeat,
    Mirror,
    Clamp,
}

impl Wrap {
    pub fn token(self) -> &'static str {
        match self {
            Self::Repeat => "repeat",
            Self::Mirror => "mirror",
            Self::Clamp => "clamp",
        }
    }
}

/// UsdTransform2d: `uv * scale`, rotated by `rotation` degrees
/// counterclockwise, then moved by `translation`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UvTransform {
    pub scale: [f64; 2],
    pub rotation: f64,
    pub translation: [f64; 2],
}

/// A joint hierarchy written as one UsdSkel `Skeleton` (ADR 0020).
#[derive(Debug, Clone, PartialEq)]
pub struct Skeleton {
    /// The root joint: a joint whose parent is not a joint.
    pub root: NodeId,
    /// The root joint and the joints below it, depth first (parents before
    /// children).
    pub joints: Vec<Joint>,
    /// The transform that becomes the `SkelRoot`: the nearest common parent
    /// of the root joint and the meshes skinned to it. `None` when that is
    /// the world: a new `SkelRoot` prim at the top holds them.
    pub skel_root: Option<NodeId>,
    /// The mesh (shape) nodes whose skinCluster uses these joints.
    pub skinned: Vec<NodeId>,
}

/// One joint of a [`Skeleton`].
#[derive(Debug, Clone, PartialEq)]
pub struct Joint {
    pub node: NodeId,
    /// The joint node's own name.
    pub name: String,
    /// Index of the parent joint in [`Skeleton::joints`]; `None` for the
    /// root.
    pub parent: Option<usize>,
    /// World matrix at bind time (`bindTransforms`).
    pub bind: DMat4,
    /// Local matrix, relative to the parent joint (`restTransforms`).
    pub rest: DMat4,
}

/// A mesh's skinning to one [`Skeleton`] (UsdSkel `SkelBindingAPI`).
#[derive(Debug, Clone, PartialEq)]
pub struct Skin {
    /// The root joint of the skeleton ([`Skeleton::root`]).
    pub skeleton: NodeId,
    /// Influences per point: `joint_indices` and `joint_weights` hold this
    /// many entries for each point.
    pub element_size: usize,
    /// Indices into [`Skeleton::joints`], `element_size` per point.
    pub joint_indices: Vec<u32>,
    /// Weights, `element_size` per point, summing to 1 for each point.
    pub joint_weights: Vec<f64>,
    /// The mesh's world matrix at bind time (`geomMatrix`).
    pub geom_bind: DMat4,
}

/// Animation baked per frame (ADR 0005).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Animation {
    /// The sampled frames, in increasing order. Empty when nothing is
    /// animated.
    pub frames: Vec<f64>,
    /// Local matrices of animated transforms and joints, one per frame.
    pub locals: HashMap<NodeId, Vec<DMat4>>,
}
