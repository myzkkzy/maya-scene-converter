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

use crate::scene::attr::{AttrData, AttrPath, Index, is_usable};
use crate::scene::graph::{Node, NodeGraph, NodeId};
use crate::scene::model::{Hierarchy, Joint, Mesh, Skeleton, Skin, Transform, TransformKind};

use super::dag::{inverse, numbers};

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
            let joint = c.source.node;
            let Some(bind) = inverse(pre) else {
                warnings.push(format!(
                    "{}: its bindPreMatrix in {} has no inverse and is not used",
                    graph.path(joint),
                    node.name
                ));
                continue;
            };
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

/// Fills [`Mesh::skin`] of every mesh deformed by a skinCluster whose
/// influences are joints of `skeletons` (#17).
///
/// - A mesh is bound to the skeleton that holds most of its influences; the
///   weights of other influences are dropped with a warning.
/// - Weights are normalized per point (Maya's `normalizeWeights` may leave
///   them unnormalized). Points without weights are bound to the root joint
///   with a warning.
/// - `geom_bind` is the skinCluster's `geomMatrix`.
pub fn bind_skins(
    graph: &NodeGraph,
    skeletons: &[Skeleton],
    meshes: &mut [Mesh],
    warnings: &mut Vec<String>,
) {
    // Joint node -> (skeleton, joint index).
    let joint_of: HashMap<NodeId, (usize, u32)> = skeletons
        .iter()
        .enumerate()
        .flat_map(|(s, skeleton)| {
            skeleton
                .joints
                .iter()
                .enumerate()
                .map(move |(j, joint)| (joint.node, (s, j as u32)))
        })
        .collect();
    let ma = AttrPath::parse("ma").expect("valid path");
    for mesh in meshes.iter_mut() {
        let Some(sc) = mesh.skin_cluster else {
            continue;
        };
        let label = graph.path(mesh.node);
        let sc_name = &graph.node(sc).name;
        // `matrix` index -> influence node.
        let influences: HashMap<u32, NodeId> = graph
            .inputs(sc, &ma)
            .filter_map(|c| match c.destination.attr.last_index() {
                Some(Index::One(i)) => Some((i, c.source.node)),
                _ => None,
            })
            .collect();
        let mut counts: HashMap<usize, usize> = HashMap::new();
        for node in influences.values() {
            if let Some(&(s, _)) = joint_of.get(node) {
                *counts.entry(s).or_default() += 1;
            }
        }
        let Some(skeleton) = counts
            .iter()
            .max_by_key(|&(&s, &n)| (n, std::cmp::Reverse(s)))
            .map(|(&s, _)| s)
        else {
            warnings.push(format!(
                "{label}: {sc_name} has no joint influences; the skin is not written"
            ));
            continue;
        };
        let mut dropped: Vec<&str> = influences
            .values()
            .filter(|node| joint_of.get(node).is_none_or(|&(s, _)| s != skeleton))
            .map(|&node| graph.node(node).name.as_str())
            .collect();
        if !dropped.is_empty() {
            dropped.sort_unstable();
            warnings.push(format!(
                "{label}: influences {} of {sc_name} are not joints of the skeleton {}; their weights are dropped",
                dropped.join(", "),
                graph.node(skeletons[skeleton].root).name
            ));
        }

        let joint = |influence: u32| {
            influences
                .get(&influence)
                .and_then(|node| joint_of.get(node))
                .filter(|&&(s, _)| s == skeleton)
                .map(|&(_, j)| j)
        };
        let mut unweighted = 0;
        let per_point: Vec<Vec<(u32, f64)>> = weight_lists(graph.node(sc), mesh.points.len())
            .into_iter()
            .map(|list| {
                let mut by_joint: std::collections::BTreeMap<u32, f64> = Default::default();
                for (influence, weight) in list {
                    if let Some(j) = joint(influence).filter(|_| weight > 0.0) {
                        *by_joint.entry(j).or_default() += weight;
                    }
                }
                let sum: f64 = by_joint.values().sum();
                if sum <= 0.0 {
                    unweighted += 1;
                    return vec![(0, 1.0)];
                }
                let mut weights: Vec<(u32, f64)> =
                    by_joint.into_iter().map(|(j, w)| (j, w / sum)).collect();
                weights.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
                weights
            })
            .collect();
        if unweighted > 0 {
            warnings.push(format!(
                "{label}: {unweighted} of {} vertices have no weights in {sc_name}; they follow the root joint",
                per_point.len()
            ));
        }
        let element_size = per_point.iter().map(Vec::len).max().unwrap_or(1).max(1);
        let mut joint_indices = Vec::with_capacity(per_point.len() * element_size);
        let mut joint_weights = Vec::with_capacity(per_point.len() * element_size);
        for weights in &per_point {
            for k in 0..element_size {
                let (j, w) = weights.get(k).copied().unwrap_or((0, 0.0));
                joint_indices.push(j);
                joint_weights.push(w);
            }
        }
        mesh.skin = Some(Skin {
            skeleton: skeletons[skeleton].root,
            element_size,
            joint_indices,
            joint_weights,
            geom_bind: matrix_attr(graph.node(sc), "gm").unwrap_or(DMat4::IDENTITY),
        });
    }
}

/// The `(matrix index, weight)` pairs of each of the first `points` points,
/// from `weightList[v].weights[i]`. Maya writes either
///
/// - `.wl[v].w[i:k]` followed by the weights of influences `i..=k`, or
/// - `.wl[v:u].w` followed, for each point, by the number of weights `n`
///   and `n` pairs `influence weight` (only the non-zero weights).
///
/// Later values replace earlier ones.
fn weight_lists(node: &Node, points: usize) -> Vec<Vec<(u32, f64)>> {
    let mut lists: Vec<std::collections::BTreeMap<u32, f64>> = vec![Default::default(); points];
    let mut set = |v: u32, i: u32, w: f64| {
        if let Some(list) = lists.get_mut(v as usize).filter(|_| is_usable(w)) {
            list.insert(i, w);
        }
    };
    for entry in &node.attrs {
        let [wl, w] = entry.path.segments.as_slice() else {
            continue;
        };
        if wl.name != "wl" || w.name != "w" {
            continue;
        }
        let (Some(points_index), Some(values)) = (wl.index, numbers(&entry.data)) else {
            continue;
        };
        match w.index {
            Some(influences) => {
                let v = points_index.start();
                for (k, &weight) in values.iter().take(influences.count()).enumerate() {
                    set(v, influences.start() + k as u32, weight);
                }
            }
            None => {
                let mut values = values.iter().copied();
                for v in points_index.start()..=points_index.end() {
                    let Some(n) = values.next() else {
                        break;
                    };
                    for _ in 0..n as usize {
                        let (Some(i), Some(weight)) = (values.next(), values.next()) else {
                            break;
                        };
                        if (0.0..=f64::from(u32::MAX)).contains(&i) {
                            set(v, i as u32, weight);
                        }
                    }
                }
            }
        }
    }
    lists
        .into_iter()
        .map(|list| list.into_iter().collect())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ma;
    use crate::scene;

    fn skin_cluster(body: &str) -> Node {
        let text = format!(
            "//Maya ASCII 2026 scene\nrequires maya \"2026\";\ncreateNode skinCluster -n \"sc\";\n{body}"
        );
        let built = scene::from_ma(&ma::parse(text.as_bytes()).unwrap());
        let id = built.graph.find("sc").unwrap();
        built.graph.node(id).clone()
    }

    #[test]
    fn weights_per_point_and_per_influence() {
        let node = skin_cluster(
            "\tsetAttr \".wl[0].w[0]\"  1;\n\
             \tsetAttr -s 2 \".wl[1].w[2:3]\"  0.25 0.75;\n",
        );
        assert_eq!(
            weight_lists(&node, 3),
            vec![vec![(0, 1.0)], vec![(2, 0.25), (3, 0.75)], vec![]]
        );
    }

    #[test]
    fn sparse_weights_of_a_range_of_points() {
        // For each point: the number of weights, then `influence weight`.
        let node = skin_cluster("\tsetAttr \".wl[0:2].w\"\n\t\t1 4 1\n\t\t2 0 0.5 7 0.5\n\t\t0;\n");
        assert_eq!(
            weight_lists(&node, 2),
            vec![vec![(4, 1.0)], vec![(0, 0.5), (7, 0.5)]]
        );
    }

    #[test]
    fn common_parent_of_chains() {
        let ids: Vec<NodeId> = {
            let text = "//Maya ASCII 2026 scene\nrequires maya \"2026\";\n\
                        createNode transform -n \"a\";\ncreateNode transform -n \"b\";\n\
                        createNode transform -n \"c\";\n";
            let built = scene::from_ma(&ma::parse(text.as_bytes()).unwrap());
            ["a", "b", "c"]
                .iter()
                .map(|n| built.graph.find(n).unwrap())
                .collect()
        };
        let (a, b, c) = (ids[0], ids[1], ids[2]);
        assert_eq!(common_parent(&[&[a, b], &[a, c]]), Some(a));
        assert_eq!(common_parent(&[&[a, b], &[a, b, c]]), Some(b));
        assert_eq!(common_parent(&[&[a], &[b]]), None);
        assert_eq!(common_parent(&[&[], &[a]]), None);
    }
}
