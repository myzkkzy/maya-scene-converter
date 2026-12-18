//! Builds the model (meshes, materials, skeletons, animation) from the node graph.
//!
//! - [`dag`]: the transform hierarchy and its matrices
//! - [`mesh`]: polygon meshes (vertices, faces, UV sets, normals)
//! - [`triangulate`]: splitting faces with holes into triangles
//!
//! Planned submodules: `units` (#11), `shading` (#13-#15), `skin` (#16, #17),
//! `anim` (#18-#20).

pub mod dag;
pub mod mesh;
pub mod triangulate;
