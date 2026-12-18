//! The DCC-independent model built from the node graph by `build/`, and
//! written by `usd/` (docs/architecture.md).
//!
//! Matrices are `glam::DMat4` in glam's convention (column vectors,
//! `world = parent * local`). [`usd_rows`] turns one into USD's row-major,
//! row-vector layout.

use glam::DMat4;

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
