//! Joint hierarchies as UsdSkel skeletons (#16, ADR 0020).
//!
//! - Each root joint (a joint whose parent is not a joint) and the joints
//!   below it make one [`Skeleton`].
//! - `bindTransforms` are the joints' world matrices at bind time: the
//!   inverse of the skinCluster's `bindPreMatrix[i]` for the joint connected
//!   to `matrix[i]`, else the joint's `bindPose`, else its current world
//!   matrix.
//! - `restTransforms` are the joints' local matrices in the file.
//! - The `SkelRoot` is the nearest common parent transform of the root
//!   joint and the meshes whose skinCluster uses its joints.

use std::collections::{HashMap, HashSet};

use glam::DMat4;

use crate::scene::attr::{AttrData, AttrPath, Index};
use crate::scene::graph::{Node, NodeGraph, NodeId};
use crate::scene::model::{Hierarchy, Joint, Mesh, Skeleton, Transform, TransformKind};

/// The skeletons of `hierarchy`, in hierarchy order.
pub fn build_skeletons(
    graph: &NodeGraph,
    hierarchy: &Hierarchy,
    meshes: &[Mesh],
    warnings: &mut Vec<String>,
) -> Vec<Skeleton> {
    let mut walk = Walk {
        binds: bind_matrices(graph, warnings),
        ancestors: HashMap::new(),
        roots: Vec::new(),
        graph,
        warnings,
    };
    let mut chain = Vec::new();
    for root in &hierarchy.roots {
        walk.visit(root, &mut chain, false);
    }
    let Walk {
        roots, ancestors, ..
    } = walk;

    let influences = influences(graph);
    roots
        .into_iter()
        .map(|(root, joints)| {
            let ids: HashSet<NodeId> = joints.iter().map(|j| j.node).collect();
            // The root joint's parents, and each skinned mesh's transform
            // with its parents.
            let mut chains: Vec<&[NodeId]> = Vec::new();
            let mut skinned = Vec::new();
            if let Some(chain) = ancestors.get(&root) {
                chains.push(&chain[..chain.len() - 1]);
            }
            for mesh in meshes {
                let skinned_by_these = mesh
                    .skin_cluster
                    .and_then(|sc| influences.get(&sc))
                    .is_some_and(|inf| inf.iter().any(|j| ids.contains(j)));
                if skinned_by_these {
                    skinned.push(mesh.node);
                    chains.extend(
                        mesh.parents
                            .iter()
                            .filter_map(|p| ancestors.get(p))
                            .map(Vec::as_slice),
                    );
                }
            }
            Skeleton {
                root,
                joints,
                skel_root: common_parent(&chains),
                skinned,
            }
        })
        .collect()
}

struct Walk<'a> {
    graph: &'a NodeGraph,
    binds: HashMap<NodeId, DMat4>,
    /// Each transform's parents and itself, from the top (first occurrence
    /// of instanced nodes).
    ancestors: HashMap<NodeId, Vec<NodeId>>,
    /// `(root joint, joints)`
    roots: Vec<(NodeId, Vec<Joint>)>,
    warnings: &'a mut Vec<String>,
}

impl Walk<'_> {
    fn visit(&mut self, t: &Transform, chain: &mut Vec<NodeId>, parent_is_joint: bool) {
        chain.push(t.node);
        self.ancestors
            .entry(t.node)
            .or_insert_with(|| chain.clone());
        let is_joint = t.kind == TransformKind::Joint;
        if is_joint && !parent_is_joint && self.roots.iter().all(|(r, _)| *r != t.node) {
            let mut joints = Vec::new();
            self.joints(t, None, &mut joints);
            self.roots.push((t.node, joints));
        }
        for child in &t.children {
            self.visit(child, chain, is_joint);
        }
        chain.pop();
    }

    fn joints(&mut self, t: &Transform, parent: Option<usize>, out: &mut Vec<Joint>) {
        if parent.is_some() && !t.inherits_transform {
            self.warnings.push(format!(
                "{}: inheritsTransform off on a joint below another joint is not supported; the joint follows its parent",
                t.path
            ));
        }
        let node = self.graph.node(t.node);
        let bind = self
            .binds
            .get(&t.node)
            .copied()
            .or_else(|| matrix_attr(node, "bps"))
            .unwrap_or(t.world);
        let index = out.len();
        out.push(Joint {
            node: t.node,
            name: t.name.clone(),
            parent,
            bind,
            rest: t.local,
        });
        for child in &t.children {
            if child.kind == TransformKind::Joint {
                self.joints(child, Some(index), out);
            } else {
                self.warnings.push(format!(
                    "{}: transforms under joints are written where they are now and do not follow the joints",
                    child.path
                ));
            }
        }
    }
}

/// The deepest node that starts every chain after the same nodes; `None`
/// when they share none (or there are no chains).
fn common_parent(chains: &[&[NodeId]]) -> Option<NodeId> {
    let (first, rest) = chains.split_first()?;
    let len = rest.iter().fold(first.len(), |len, chain| {
        first[..len]
            .iter()
            .zip(chain.iter())
            .take_while(|(a, b)| a == b)
            .count()
    });
    len.checked_sub(1).map(|i| first[i])
}

/// The nodes connected to each skinCluster's `matrix` elements.
fn influences(graph: &NodeGraph) -> HashMap<NodeId, Vec<NodeId>> {
    let ma = AttrPath::parse("ma").expect("valid path");
    graph
        .nodes_of_type("skinCluster")
        .map(|sc| {
            let joints = graph.inputs(sc, &ma).map(|c| c.source.node).collect();
            (sc, joints)
        })
        .collect()
}

/// The world matrix at bind time of every joint connected to a skinCluster:
/// the inverse of `bindPreMatrix[i]` for `matrix[i]`.
fn bind_matrices(graph: &NodeGraph, warnings: &mut Vec<String>) -> HashMap<NodeId, DMat4> {
    let ma = AttrPath::parse("ma").expect("valid path");
    let mut binds: HashMap<NodeId, (DMat4, NodeId)> = HashMap::new();
    for sc in graph.nodes_of_type("skinCluster") {
        let node = graph.node(sc);
        let pre: HashMap<u32, DMat4> = node
            .elements(".pm")
            .filter_map(|e| match (e.path.last_index(), &e.data) {
                (Some(Index::One(i)), AttrData::Matrix(m)) => Some((i, maya_matrix(m))),
                _ => None,
            })
            .collect();
        for c in graph.inputs(sc, &ma) {
            let Some(Index::One(i)) = c.destination.attr.last_index() else {
                continue;
            };
            let Some(pre) = pre.get(&i) else {
                continue;
            };
            let bind = pre.inverse();
            let joint = c.source.node;
            match binds.get(&joint) {
                None => {
                    binds.insert(joint, (bind, sc));
                }
                Some((first, first_sc)) if !first.abs_diff_eq(bind, 1e-6) => {
                    warnings.push(format!(
                        "{}: skinClusters {} and {} were bound in different poses; using {}",
                        graph.path(joint),
                        graph.node(*first_sc).name,
                        node.name,
                        graph.node(*first_sc).name
                    ));
                }
                Some(_) => {}
            }
        }
    }
    binds.into_iter().map(|(j, (m, _))| (j, m)).collect()
}

/// A `-type "matrix"` value set on the plain attribute `name`.
fn matrix_attr(node: &Node, name: &str) -> Option<DMat4> {
    node.attrs
        .iter()
        .rev()
        .find_map(|e| match (&e.data, e.path.segments.as_slice()) {
            (AttrData::Matrix(m), [s]) if s.name == name && s.index.is_none() => {
                Some(maya_matrix(m))
            }
            _ => None,
        })
}

/// Maya's 16 values (row by row, row vectors, translation in the last row)
/// as a glam matrix: the rows are glam's columns.
fn maya_matrix(m: &[f64; 16]) -> DMat4 {
    DMat4::from_cols_array(m)
}
