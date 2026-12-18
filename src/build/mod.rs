//! Builds the model (meshes, materials, skeletons, animation) from the node graph.
//!
//! - [`dag`]: the transform hierarchy and its matrices
//! - [`mesh`]: polygon meshes (vertices, faces, UV sets, normals)
//! - [`shading`]: which material each face uses
//! - [`triangulate`]: splitting faces with holes into triangles
//! - [`units`]: scene units and up axis
//!
//! Planned submodules: `skin` (#16, #17),
//! `anim` (#18-#20).

pub mod anim;
pub mod dag;
pub mod mesh;
pub mod shading;
pub mod skin;
pub mod texture;
pub mod triangulate;
pub mod units;
