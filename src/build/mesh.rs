//! Mesh nodes to [`Mesh`] (#10): vertices, faces, UV sets and normals.
//!
//! A mesh node stores its shape as
//! - `.vt[i]`: vertex positions, plus `.pt[i]` tweaks added to them
//! - `.ed[i]`: edges `(start, end, smooth)`; `smooth` is 0 for a hard edge
//! - `.fc[i]`: faces as `polyFaces` data: `f n e...` (the face's edges; a
//!   negative `e` is edge `-e - 1` walked backwards), `h n e...` (a hole in
//!   the face before), `mu set n uv...` (UV indices of the loop before),
//!   `mc set n c...` (color indices, not used)
//! - `.uvst[s].uvsn` / `.uvst[s].uvsp[i]`: UV set names and UV values
//!
//! A mesh with deformers (a skinned mesh, for example) has no shape of its
//! own in the file: it comes through the deformers from an intermediate
//! ("Orig") mesh, whose shape is used as is. Construction history is not
//! evaluated (ADR 0006).

use std::collections::{BTreeMap, HashMap, HashSet};

use glam::DVec3;

use super::dag::{numbers, scalar};
use super::triangulate::{newell, triangulate};
use crate::scene::attr::{AttrData, Value, is_usable};
use crate::scene::graph::{Node, NodeGraph, NodeId};
use crate::scene::model::{Mesh, UvSet};

/// Builds every visible (non-intermediate) mesh of `graph`.
pub fn build_meshes(graph: &NodeGraph, warnings: &mut Vec<String>) -> Vec<Mesh> {
    graph
        .nodes_of_type("mesh")
        .filter(|&id| scalar(graph.node(id), "io").is_none_or(|v| v == 0.0))
        .filter_map(|id| build_mesh(graph, id, warnings))
        .collect()
}

/// Builds the mesh node `id`, or returns `None` with a warning when its shape
/// cannot be read.
pub fn build_mesh(graph: &NodeGraph, id: NodeId, warnings: &mut Vec<String>) -> Option<Mesh> {
    let label = graph.path(id);
    let mut skin_cluster = None;
    let source = geometry_source(graph, id, &label, &mut skin_cluster, warnings)?;
    let src = graph.node(source);
    if source != id && has_tweaks(graph.node(id)) {
        warnings.push(format!(
            "{label}: vertex tweaks on a deformed mesh are not applied"
        ));
    }
    if locked_normals(src) {
        warnings.push(format!(
            "{label}: locked normals are not supported yet; normals are computed from hard and soft edges"
        ));
    }
    match read_shape(src) {
        Ok((mut mesh, problems)) => {
            let node = graph.node(id);
            mesh.node = id;
            mesh.name = node.name.clone();
            mesh.parents = graph.parents(id).collect();
            mesh.skin_cluster = skin_cluster;
            mesh.double_sided = scalar(node, "ds").is_none_or(|v| v != 0.0);
            mesh.visible = scalar(node, "v").is_none_or(|v| v != 0.0);
            if problems.broken_faces > 0 {
                warnings.push(format!(
                    "{label}: {} faces with holes could not be triangulated cleanly",
                    problems.broken_faces
                ));
            }
            for set in problems.missing_uvs {
                warnings.push(format!(
                    "{label}: UV set {set} uses missing UVs; (0, 0) is used for them"
                ));
            }
            Some(mesh)
        }
        Err(e) => {
            warnings.push(format!("{label}: {e}; skipped"));
            None
        }
    }
}

/// Deformers whose input geometry is used as the mesh's shape.
fn is_deformer(node_type: &str) -> bool {
    matches!(
        node_type,
        "skinCluster"
            | "tweak"
            | "blendShape"
            | "cluster"
            | "ffd"
            | "wire"
            | "nonLinear"
            | "softMod"
            | "sculpt"
            | "jiggle"
            | "deltaMush"
            | "tension"
            | "wrap"
            | "shrinkWrap"
            | "proximityWrap"
    )
}

/// The mesh node that holds the shape of `id`: `id` itself, or the
/// intermediate mesh at the start of its deformer chain. The first
/// skinCluster on the way goes to `skin_cluster`.
fn geometry_source(
    graph: &NodeGraph,
    id: NodeId,
    label: &str,
    skin_cluster: &mut Option<NodeId>,
    warnings: &mut Vec<String>,
) -> Option<NodeId> {
    let mut current = id;
    let mut ignored: Vec<&str> = Vec::new();
    // Chains of groupParts can be long (one per material assignment), so
    // there is no length limit; only a loop stops the walk.
    let mut visited = HashSet::new();
    while visited.insert(current) {
        let node = graph.node(current);
        let node_type = node.node_type.as_str();
        if node_type == "mesh" && node.elements(".fc").next().is_some() {
            if !ignored.is_empty() {
                warnings.push(format!(
                    "{label}: {} not evaluated; the undeformed shape is used",
                    ignored.join(", ")
                ));
            }
            return Some(current);
        }
        if node_type.starts_with("poly") {
            warnings.push(format!(
                "{label}: the shape comes from construction history ({node_type}), which is not evaluated; skipped (delete the history in Maya)"
            ));
            return None;
        }
        // The connection that brings the geometry in: `inMesh` of a mesh,
        // `inputGeometry` of a deformer (`ip[0].ig`) or of groupParts (`ig`).
        let mut inputs = graph.connections_into(current);
        let input = match node_type {
            "mesh" => inputs.find(|c| c.destination.attr.to_string() == "i"),
            "groupParts" => inputs.find(|c| c.destination.attr.to_string() == "ig"),
            t if is_deformer(t) => inputs.find(|c| {
                let attr = &c.destination.attr;
                attr.root() == "ip" && attr.segments.last().is_some_and(|s| s.name == "ig")
            }),
            other => {
                warnings.push(format!(
                    "{label}: the shape comes from a {other} node, which is not supported; skipped"
                ));
                return None;
            }
        };
        let Some(input) = input else {
            warnings.push(format!(
                "{label}: no vertices or faces in the file; skipped"
            ));
            return None;
        };
        if node_type == "skinCluster" {
            if skin_cluster.is_some() {
                warnings.push(format!(
                    "{label}: several skinClusters deform the mesh; only the nearest is used"
                ));
            } else {
                *skin_cluster = Some(current);
            }
        }
        if is_deformer(node_type)
            && !matches!(node_type, "skinCluster" | "tweak")
            && !ignored.contains(&node_type)
        {
            ignored.push(node_type);
        }
        current = input.source.node;
    }
    warnings.push(format!("{label}: the geometry input chain loops; skipped"));
    None
}

fn has_tweaks(node: &Node) -> bool {
    node.elements(".pt")
        .filter_map(|e| numbers(&e.data))
        .any(|v| v.iter().any(|x| *x != 0.0))
}

/// Maya writes `1e+20` for normals that are not locked.
fn locked_normals(node: &Node) -> bool {
    node.elements(".n")
        .filter_map(|e| numbers(&e.data))
        .any(|v| v.iter().any(|x| x.abs() < 1e19))
}

/// The elements of the multi attribute `path`, `width` numbers each, placed
/// by their indices. Elements that are not set stay `None`.
///
/// Fails when an index is far beyond the number of elements in the file
/// (`.vt[4000000000]` in a small mesh): the file is damaged, and the array
/// would not fit into memory.
fn read_array(node: &Node, path: &str, width: usize) -> Result<Vec<Option<Vec<f64>>>, String> {
    let mut out: Vec<Option<Vec<f64>>> = Vec::new();
    let mut limit = 1 << 20;
    for entry in node.elements(path) {
        let (Some(index), Some(values)) = (entry.path.last_index(), numbers(&entry.data)) else {
            continue;
        };
        limit += 16 * (values.len() / width);
        for (k, chunk) in values.chunks_exact(width).take(index.count()).enumerate() {
            let i = index.start() as usize + k;
            if i >= limit {
                return Err(format!(
                    "{path}[{i}] is far beyond the other elements; the data looks damaged"
                ));
            }
            if out.len() <= i {
                out.resize(i + 1, None);
            }
            out[i] = Some(chunk.to_vec());
        }
    }
    Ok(out)
}

/// One loop of a face: corners as `(vertex, outgoing edge, reversed)`, and
/// the UV indices per UV set index.
#[derive(Debug, Default)]
struct RawLoop {
    vertices: Vec<u32>,
    edges: Vec<u32>,
    uvs: HashMap<u32, Vec<i64>>,
}

/// A face of the Maya mesh.
#[derive(Debug, Default)]
struct RawFace {
    /// Its index in `.fc`.
    index: u32,
    /// The first loop is the outer boundary, the others are holes.
    loops: Vec<RawLoop>,
}

/// What did not go well while a mesh was built.
#[derive(Debug, Default)]
struct Problems {
    /// Faces with holes that did not triangulate cleanly.
    broken_faces: usize,
    /// Names of the UV sets whose faces use UVs that are not there.
    missing_uvs: Vec<String>,
}

/// The UV index of a corner without a UV.
const NO_UV: i64 = -1;

fn read_shape(node: &Node) -> Result<(Mesh, Problems), String> {
    let points: Vec<DVec3> = {
        // Numbers that cannot be used were reported when the file was read.
        let sum = |a: f64, b: f64| Some(a + b).filter(|v| is_usable(*v)).unwrap_or(0.0);
        let vt = read_array(node, ".vt", 3)?;
        let pt = read_array(node, ".pt", 3)?;
        vt.iter()
            .enumerate()
            .map(|(i, v)| {
                let v = v.as_deref().unwrap_or(&[0.0; 3]);
                let t = pt.get(i).and_then(|t| t.as_deref()).unwrap_or(&[0.0; 3]);
                DVec3::new(sum(v[0], t[0]), sum(v[1], t[1]), sum(v[2], t[2]))
            })
            .collect()
    };
    if points.is_empty() {
        return Err("no vertices".into());
    }
    // `as` would make vertex 0 of -1 and nan.
    let vertex = |v: f64| {
        if v >= 0.0 && v < f64::from(u32::MAX) {
            v as u32
        } else {
            u32::MAX
        }
    };
    let edges: Vec<(u32, u32, bool)> = read_array(node, ".ed", 3)?
        .iter()
        .map(|e| {
            let e = e.as_deref().unwrap_or(&[0.0; 3]);
            (vertex(e[0]), vertex(e[1]), e[2] != 0.0)
        })
        .collect();
    let faces = read_faces(node, &edges, points.len())?;
    let uv_sets = read_uv_sets(node)?;
    Ok(assemble(points, &edges, &faces, uv_sets))
}

/// Parses the `polyFaces` data of `.fc`. Only the first entry says
/// `-type "polyFaces"`; the entries after it are written without a type.
/// Faces are placed by their index; a later value replaces an earlier one.
fn read_faces(
    node: &Node,
    edges: &[(u32, u32, bool)],
    n_points: usize,
) -> Result<Vec<RawFace>, String> {
    let mut by_index: BTreeMap<u32, RawFace> = BTreeMap::new();
    for entry in node.elements(".fc") {
        let values: &[Value] = match &entry.data {
            AttrData::Raw { ty, values } if ty == "polyFaces" => values,
            AttrData::Values(values) => values,
            other => return Err(format!("unexpected face data {other:?}")),
        };
        let first = entry.path.last_index().map_or(0, |i| i.start());
        let mut faces: Vec<RawFace> = Vec::new();
        let mut tokens = values.iter();
        let int = |tokens: &mut std::slice::Iter<Value>| -> Result<i64, String> {
            tokens
                .next()
                .and_then(Value::as_i64)
                .ok_or_else(|| "malformed polyFaces data".to_string())
        };
        while let Some(token) = tokens.next() {
            match token.as_str() {
                key @ ("f" | "h") => {
                    let n = int(&mut tokens)?;
                    let mut ring = RawLoop::default();
                    // End vertex of each directed edge, to check the loop.
                    let mut ends = Vec::new();
                    for _ in 0..n {
                        let e = int(&mut tokens)?;
                        // `!e` is `-e - 1`, which could overflow.
                        let (index, reversed) = if e >= 0 { (e, false) } else { (!e, true) };
                        let &(a, b, _) = edges
                            .get(index as usize)
                            .ok_or_else(|| format!("face uses missing edge {index}"))?;
                        let (start, end) = if reversed { (b, a) } else { (a, b) };
                        if start.max(end) as usize >= n_points {
                            return Err(format!("edge {index} uses a missing vertex"));
                        }
                        ring.vertices.push(start);
                        ring.edges.push(index as u32);
                        ends.push(end);
                    }
                    let closed = (0..ends.len())
                        .all(|k| ends[k] == ring.vertices[(k + 1) % ring.vertices.len()]);
                    if ring.vertices.len() < 3 || !closed {
                        return Err(format!(
                            "face {} is not a closed loop of edges",
                            (first as usize + faces.len()).saturating_sub(usize::from(key == "h"))
                        ));
                    }
                    if key == "f" {
                        let index = u32::try_from(faces.len())
                            .ok()
                            .and_then(|k| first.checked_add(k))
                            .ok_or("too many faces")?;
                        faces.push(RawFace {
                            index,
                            loops: vec![ring],
                        });
                    } else {
                        let face = faces.last_mut().ok_or("a hole before any face")?;
                        face.loops.push(ring);
                    }
                }
                key @ ("mu" | "mc") => {
                    let set = int(&mut tokens)?;
                    let n = int(&mut tokens)?;
                    let indices = (0..n)
                        .map(|_| int(&mut tokens))
                        .collect::<Result<Vec<_>, _>>()?;
                    if key == "mu" {
                        let ring = faces
                            .last_mut()
                            .and_then(|f| f.loops.last_mut())
                            .ok_or("UVs before any face")?;
                        if indices.len() != ring.vertices.len() {
                            return Err("UV count does not match the face".into());
                        }
                        if let Ok(set) = u32::try_from(set) {
                            ring.uvs.insert(set, indices);
                        }
                    }
                }
                other => return Err(format!("unsupported polyFaces item {other:?}")),
            }
        }
        by_index.extend(faces.into_iter().map(|f| (f.index, f)));
    }
    if by_index.is_empty() {
        return Err("no faces".into());
    }
    Ok(by_index.into_values().collect())
}

fn read_uv_sets(node: &Node) -> Result<Vec<(u32, UvSet)>, String> {
    let usable = |v: f64| if is_usable(v) { v } else { 0.0 };
    let mut indices: Vec<u32> = node
        .attrs
        .iter()
        .filter(|e| e.path.root() == "uvst")
        .filter_map(|e| e.path.segments[0].index.map(|i| i.start()))
        .collect();
    indices.sort_unstable();
    indices.dedup();
    indices
        .into_iter()
        .map(|i| {
            let name = match node.attr(&format!(".uvst[{i}].uvsn")) {
                Some(AttrData::String(s)) => s.clone(),
                _ => format!("map{}", i + 1),
            };
            let values = read_array(node, &format!(".uvst[{i}].uvsp"), 2)?
                .into_iter()
                .map(|v| v.map_or([0.0, 0.0], |v| [usable(v[0]), usable(v[1])]))
                .collect();
            Ok((
                i,
                UvSet {
                    name,
                    values,
                    indices: Vec::new(),
                },
            ))
        })
        .collect()
}

/// A face corner: its vertex, the position of its face, and its UV index per
/// set ([`NO_UV`] without one).
struct Corner {
    vertex: u32,
    face: usize,
    uvs: Vec<i64>,
}

fn assemble(
    points: Vec<DVec3>,
    edges: &[(u32, u32, bool)],
    faces: &[RawFace],
    uv_sets: Vec<(u32, UvSet)>,
) -> (Mesh, Problems) {
    let mut problems = Problems::default();
    // Corner ids, face by face and loop by loop.
    let mut corners: Vec<Corner> = Vec::new();
    let mut loops: Vec<Vec<Vec<usize>>> = Vec::with_capacity(faces.len());
    for (f, face) in faces.iter().enumerate() {
        let mut face_loops = Vec::with_capacity(face.loops.len());
        for ring in &face.loops {
            let ids: Vec<usize> = (0..ring.vertices.len())
                .map(|k| {
                    corners.push(Corner {
                        vertex: ring.vertices[k],
                        face: f,
                        uvs: uv_sets
                            .iter()
                            .map(|(set, _)| ring.uvs.get(set).map_or(NO_UV, |uv| uv[k]))
                            .collect(),
                    });
                    corners.len() - 1
                })
                .collect();
            face_loops.push(ids);
        }
        loops.push(face_loops);
    }
    let corner_points: Vec<DVec3> = corners.iter().map(|c| points[c.vertex as usize]).collect();
    let face_normals: Vec<DVec3> = loops
        .iter()
        .map(|face| newell(&corner_points, &face[0]))
        .collect();
    let normals = corner_normals(edges, faces, &loops, &corners, &face_normals);

    // Faces with holes become triangles.
    let mut counts = Vec::with_capacity(faces.len());
    let mut sources = Vec::with_capacity(faces.len());
    let mut order: Vec<usize> = Vec::with_capacity(corners.len());
    for (f, face) in loops.iter().enumerate() {
        if face.len() == 1 {
            counts.push(face[0].len() as u32);
            sources.push(faces[f].index);
            order.extend(&face[0]);
        } else {
            let (triangles, clean) = triangulate(&corner_points, &face[0], &face[1..]);
            problems.broken_faces += usize::from(!clean);
            for t in triangles {
                // A bridge to a hole uses its two end vertices twice, which
                // can leave zero-area triangles with a repeated vertex. USD
                // readers reject those, and they cover nothing.
                let [a, b, c] = t.map(|corner| corners[corner].vertex);
                if a == b || b == c || c == a {
                    continue;
                }
                counts.push(3);
                sources.push(faces[f].index);
                order.extend(t);
            }
        }
    }

    let uv_sets = uv_sets
        .into_iter()
        .enumerate()
        .map(|(s, (_, mut set))| {
            // Face-vertices without a UV in this set use one extra (0, 0).
            let count = set.values.len();
            let mut missing = None;
            let mut bad = false;
            set.indices = order
                .iter()
                .map(|&c| {
                    let uv = corners[c].uvs[s];
                    match usize::try_from(uv) {
                        Ok(i) if i < count => i as u32,
                        _ => {
                            bad |= uv != NO_UV;
                            *missing.get_or_insert_with(|| {
                                set.values.push([0.0, 0.0]);
                                count as u32
                            })
                        }
                    }
                })
                .collect();
            if bad {
                problems.missing_uvs.push(set.name.clone());
            }
            set
        })
        .collect();

    let mesh = Mesh {
        points,
        face_vertex_counts: counts,
        face_sources: sources,
        face_vertex_indices: order.iter().map(|&c| corners[c].vertex).collect(),
        uv_sets,
        normals: order.iter().map(|&c| normals[c]).collect(),
        ..Mesh::default()
    };
    (mesh, problems)
}

/// One normal per corner. Corners of faces that meet at a vertex across a
/// smooth (soft) edge share a normal: the normalized sum of their faces'
/// area-weighted normals. Across hard edges each face keeps its own normal.
fn corner_normals(
    edges: &[(u32, u32, bool)],
    faces: &[RawFace],
    loops: &[Vec<Vec<usize>>],
    corners: &[Corner],
    face_normals: &[DVec3],
) -> Vec<DVec3> {
    let mut groups = UnionFind::new(corners.len());
    // For each edge, the corners at its two ends in every face that uses it.
    let mut uses: HashMap<u32, Vec<[(u32, usize); 2]>> = HashMap::new();
    for (face, face_loops) in faces.iter().zip(loops) {
        for (ring, ids) in face.loops.iter().zip(face_loops) {
            for k in 0..ids.len() {
                let next = (k + 1) % ids.len();
                uses.entry(ring.edges[k])
                    .or_default()
                    .push([(ring.vertices[k], ids[k]), (ring.vertices[next], ids[next])]);
            }
        }
    }
    for (edge, list) in &uses {
        if !edges[*edge as usize].2 {
            continue; // hard edge
        }
        let [first, rest @ ..] = list.as_slice() else {
            continue;
        };
        for other in rest {
            for &(vertex, corner) in first {
                if let Some(&(_, c)) = other.iter().find(|(v, _)| *v == vertex) {
                    groups.union(corner, c);
                }
            }
        }
    }

    let mut sums: HashMap<usize, (DVec3, HashSet<usize>)> = HashMap::new();
    for (c, corner) in corners.iter().enumerate() {
        let (sum, seen) = sums.entry(groups.find(c)).or_default();
        if seen.insert(corner.face) {
            *sum += face_normals[corner.face];
        }
    }
    (0..corners.len())
        .map(|c| {
            let sum = sums[&groups.find(c)].0;
            sum.try_normalize()
                .or_else(|| face_normals[corners[c].face].try_normalize())
                .unwrap_or(DVec3::Y)
        })
        .collect()
}

struct UnionFind {
    parent: Vec<usize>,
}

impl UnionFind {
    fn new(n: usize) -> Self {
        Self {
            parent: (0..n).collect(),
        }
    }

    fn find(&mut self, mut x: usize) -> usize {
        while self.parent[x] != x {
            self.parent[x] = self.parent[self.parent[x]];
            x = self.parent[x];
        }
        x
    }

    fn union(&mut self, a: usize, b: usize) {
        let (a, b) = (self.find(a), self.find(b));
        if a != b {
            self.parent[a] = b;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ma;
    use crate::scene;

    fn build(text: &str) -> (Vec<Mesh>, Vec<String>) {
        let built = scene::from_ma(&ma::parse(text.as_bytes()).unwrap());
        assert!(built.warnings.is_empty(), "{:?}", built.warnings);
        let mut warnings = Vec::new();
        let meshes = build_meshes(&built.graph, &mut warnings);
        (meshes, warnings)
    }

    /// Two quads sharing the edge 1-4, on the XZ plane facing +Y:
    ///
    /// ```text
    /// 3---4---5
    /// | 0 | 1 |
    /// 0---1---2   (z = 0 at the bottom row, z = -1 at the top)
    /// ```
    fn plane(middle_edge_smooth: bool, extra: &str) -> String {
        let flag = if middle_edge_smooth { 1 } else { 0 };
        format!(
            r#"createNode transform -n "p";
createNode mesh -n "pShape" -p "p";
	setAttr -s 6 ".vt[0:5]" 0 0 0 1 0 0 2 0 0 0 0 -1 1 0 -1 2 0 -1;
	setAttr -s 7 ".ed[0:6]" 0 1 0 1 2 0 3 4 0 4 5 0 0 3 0 1 4 {flag} 2 5 0;
	setAttr -s 2 ".fc[0:1]" -type "polyFaces"
		f 4 0 5 -3 -5
		mu 0 4 0 1 4 3
		f 4 1 6 -4 -6
		mu 0 4 1 2 5 4;
	setAttr ".uvst[0].uvsn" -type "string" "map1";
	setAttr -s 6 ".uvst[0].uvsp[0:5]" -type "float2" 0 0 0.5 0 1 0 0 1 0.5 1 1 1;
{extra}"#
        )
    }

    #[test]
    fn plane_vertices_faces_and_uvs() {
        let (meshes, warnings) = build(&plane(false, ""));
        assert!(warnings.is_empty(), "{warnings:?}");
        let m = &meshes[0];
        assert_eq!(m.name, "pShape");
        assert_eq!(m.points.len(), 6);
        assert_eq!(m.face_vertex_counts, vec![4, 4]);
        assert_eq!(m.face_vertex_indices, vec![0, 1, 4, 3, 1, 2, 5, 4]);
        assert_eq!(m.uv_sets.len(), 1);
        assert_eq!(m.uv_sets[0].name, "map1");
        assert_eq!(m.uv_sets[0].values.len(), 6);
        assert_eq!(m.uv_sets[0].indices, vec![0, 1, 4, 3, 1, 2, 5, 4]);
        assert!(m.double_sided && m.visible);
        // Counter-clockwise seen from +Y: all normals point up.
        assert!(m.normals.iter().all(|n| n.abs_diff_eq(DVec3::Y, 1e-12)));
    }

    #[test]
    fn hard_and_soft_edges() {
        // Fold the right quad down by moving 2 and 5 to y = -1.
        let fold = "\tsetAttr \".pt[2]\" -type \"float3\" 0 -1 0;\n\tsetAttr \".pt[5]\" -type \"float3\" 0 -1 0;\n";
        let (hard, _) = build(&plane(false, fold));
        let (soft, _) = build(&plane(true, fold));
        let right = (DVec3::new(1.0, 1.0, 0.0)).normalize();
        // Corner 1 of face 0 (vertex 1) and corner 0 of face 1 (vertex 1).
        assert!(hard[0].normals[1].abs_diff_eq(DVec3::Y, 1e-12));
        assert!(hard[0].normals[4].abs_diff_eq(right, 1e-12));
        let shared = (DVec3::Y + right * 2f64.sqrt()).normalize();
        assert!(
            soft[0].normals[1].abs_diff_eq(shared, 1e-12),
            "{}",
            soft[0].normals[1]
        );
        assert!(soft[0].normals[4].abs_diff_eq(shared, 1e-12));
        // Corners away from the soft edge keep the face normals.
        assert!(soft[0].normals[0].abs_diff_eq(DVec3::Y, 1e-12));
        assert!(soft[0].normals[5].abs_diff_eq(right, 1e-12));
        // The tweaks moved the points.
        assert_eq!(soft[0].points[2], DVec3::new(2.0, -1.0, 0.0));
    }

    #[test]
    fn second_uv_set_and_faces_without_uvs() {
        let text = plane(false, "").replace(
            "\t\tmu 0 4 1 2 5 4;",
            "\t\tmu 0 4 1 2 5 4\n\t\tmu 1 4 0 1 2 3;",
        ) + "\tsetAttr \".uvst[1].uvsn\" -type \"string\" \"lightmap\";\n\tsetAttr -s 4 \".uvst[1].uvsp[0:3]\" -type \"float2\" 0 0 1 0 1 1 0 1;\n";
        let (meshes, warnings) = build(&text);
        assert!(warnings.is_empty(), "{warnings:?}");
        let set = &meshes[0].uv_sets[1];
        assert_eq!(set.name, "lightmap");
        // Face 0 has no UVs in this set: it uses the extra (0, 0) at index 4.
        assert_eq!(set.values.len(), 5);
        assert_eq!(set.indices, vec![4, 4, 4, 4, 0, 1, 2, 3]);
    }

    #[test]
    fn untyped_continuation_of_faces() {
        let text = plane(false, "").replace(
            "\tsetAttr -s 2 \".fc[0:1]\" -type \"polyFaces\"\n\t\tf 4 0 5 -3 -5\n\t\tmu 0 4 0 1 4 3\n\t\tf 4 1 6 -4 -6\n\t\tmu 0 4 1 2 5 4;",
            "\tsetAttr \".fc[0]\" -type \"polyFaces\"\n\t\tf 4 0 5 -3 -5\n\t\tmu 0 4 0 1 4 3;\n\tsetAttr \".fc[1]\"\n\t\tf 4 1 6 -4 -6\n\t\tmu 0 4 1 2 5 4;",
        );
        let (meshes, warnings) = build(&text);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(meshes[0].face_vertex_counts, vec![4, 4]);
    }

    #[test]
    fn face_with_a_hole_is_triangulated() {
        // A 4x4 square with a 2x2 hole, facing +Y.
        let text = r#"createNode transform -n "h";
createNode mesh -n "hShape" -p "h";
	setAttr -s 8 ".vt[0:7]" 0 0 0 4 0 0 4 0 -4 0 0 -4 1 0 -1 3 0 -1 3 0 -3 1 0 -3;
	setAttr -s 8 ".ed[0:7]" 0 1 0 1 2 0 2 3 0 3 0 0 4 5 0 5 6 0 6 7 0 7 4 0;
	setAttr ".fc[0]" -type "polyFaces"
		f 4 0 1 2 3
		h 4 -8 -7 -6 -5;
"#;
        let (meshes, warnings) = build(text);
        assert!(warnings.is_empty(), "{warnings:?}");
        let m = &meshes[0];
        assert_eq!(m.face_vertex_counts, vec![3; 8]);
        assert_eq!(m.face_vertex_indices.len(), 24);
        assert!(m.normals.iter().all(|n| n.abs_diff_eq(DVec3::Y, 1e-12)));
        // The triangles cover the square minus the hole.
        let area: f64 = m
            .face_vertex_indices
            .chunks(3)
            .map(|t| {
                let [a, b, c] = [t[0], t[1], t[2]].map(|i| m.points[i as usize]);
                (b - a).cross(c - a).y / 2.0
            })
            .sum();
        assert!((area - 12.0).abs() < 1e-12);
    }

    #[test]
    fn skinned_mesh_uses_the_intermediate_shape() {
        let text = plane(false, "").replace(
            "createNode mesh -n \"pShape\" -p \"p\";",
            "createNode mesh -n \"pShapeOrig\" -p \"p\";\n\tsetAttr \".io\" yes;",
        ) + r#"createNode mesh -n "pShape" -p "p";
createNode skinCluster -n "skin";
createNode groupParts -n "gp";
connectAttr "pShapeOrig.w" "gp.ig";
connectAttr "gp.og" "skin.ip[0].ig";
connectAttr "skin.og[0]" "pShape.i";
"#;
        let (meshes, warnings) = build(&text);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(meshes.len(), 1);
        assert_eq!(meshes[0].name, "pShape");
        assert_eq!(meshes[0].points.len(), 6);
    }

    #[test]
    fn long_groupparts_chains_and_loops() {
        let orig = plane(false, "").replace(
            "createNode mesh -n \"pShape\" -p \"p\";",
            "createNode mesh -n \"pShapeOrig\" -p \"p\";\n\tsetAttr \".io\" yes;",
        );
        // 100 groupParts between the intermediate mesh and the visible one.
        let mut text = orig.clone() + "createNode mesh -n \"pShape\" -p \"p\";\n";
        let mut previous = "pShapeOrig.w".to_string();
        for i in 0..100 {
            text += &format!(
                "createNode groupParts -n \"gp{i}\";\nconnectAttr \"{previous}\" \"gp{i}.ig\";\n"
            );
            previous = format!("gp{i}.og");
        }
        text += &format!("connectAttr \"{previous}\" \"pShape.i\";\n");
        let (meshes, warnings) = build(&text);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(meshes.len(), 1);

        let looped = orig
            + "createNode mesh -n \"pShape\" -p \"p\";\ncreateNode groupParts -n \"a\";\ncreateNode groupParts -n \"b\";\nconnectAttr \"a.og\" \"b.ig\";\nconnectAttr \"b.og\" \"a.ig\";\nconnectAttr \"b.og\" \"pShape.i\";\n";
        let (meshes, warnings) = build(&looped);
        assert!(meshes.is_empty());
        assert_eq!(
            warnings,
            vec!["|p|pShape: the geometry input chain loops; skipped"]
        );
    }

    #[test]
    fn other_deformers_are_reported() {
        let text = plane(false, "").replace(
            "createNode mesh -n \"pShape\" -p \"p\";",
            "createNode mesh -n \"pShapeOrig\" -p \"p\";\n\tsetAttr \".io\" yes;",
        ) + "createNode mesh -n \"pShape\" -p \"p\";\ncreateNode blendShape -n \"bs\";\nconnectAttr \"pShapeOrig.w\" \"bs.ip[0].ig\";\nconnectAttr \"bs.og[0]\" \"pShape.i\";\n";
        let (meshes, warnings) = build(&text);
        assert_eq!(meshes.len(), 1);
        assert_eq!(
            warnings,
            vec!["|p|pShape: blendShape not evaluated; the undeformed shape is used"]
        );
    }

    #[test]
    fn construction_history_is_skipped() {
        let (meshes, warnings) = build(
            "createNode transform -n \"c\";\ncreateNode mesh -n \"cShape\" -p \"c\";\ncreateNode polyCube -n \"polyCube1\";\nconnectAttr \"polyCube1.out\" \"cShape.i\";\n",
        );
        assert!(meshes.is_empty());
        assert_eq!(warnings.len(), 1);
        assert!(
            warnings[0].contains("construction history (polyCube)"),
            "{warnings:?}"
        );
    }

    #[test]
    fn mesh_without_shape_is_skipped() {
        let (meshes, warnings) =
            build("createNode transform -n \"e\";\ncreateNode mesh -n \"eShape\" -p \"e\";\n");
        assert!(meshes.is_empty());
        assert_eq!(
            warnings,
            vec!["|e|eShape: no vertices or faces in the file; skipped"]
        );
    }

    #[test]
    fn locked_normals_are_reported() {
        let (meshes, warnings) = build(&plane(
            false,
            "\tsetAttr \".n[0]\" -type \"float3\" 0 1 0;\n",
        ));
        assert_eq!(meshes.len(), 1);
        assert!(warnings[0].contains("locked normals"), "{warnings:?}");
    }

    #[test]
    fn open_face_loops_are_errors() {
        // The last edge of face 1 starts at vertex 3 instead of 4.
        let text = plane(false, "").replace("f 4 1 6 -4 -6", "f 4 1 6 -4 -5");
        let (meshes, warnings) = build(&text);
        assert!(meshes.is_empty());
        assert_eq!(
            warnings,
            vec!["|p|pShape: face 1 is not a closed loop of edges; skipped"]
        );
    }

    #[test]
    fn broken_faces_are_errors() {
        let text = plane(false, "").replace("f 4 1 6 -4 -6", "f 4 1 60 -4 -6");
        let (meshes, warnings) = build(&text);
        assert!(meshes.is_empty());
        assert_eq!(
            warnings,
            vec!["|p|pShape: face uses missing edge 60; skipped"]
        );
    }
}
