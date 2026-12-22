//! The node graph: Maya's dependency graph as written in the scene
//! (ADR 0004). Nodes with their type, DAG parent and attribute values, and
//! the connections between attributes.
//!
//! Nothing is evaluated here: values are kept in file order as written, and
//! the code that builds the model (`build/`) decides what they mean.

use std::collections::{HashMap, HashSet};
use std::fmt;

use super::attr::{AttrData, AttrPath, Index, Value};

/// Index of a node in its [`NodeGraph`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NodeId(pub usize);

/// One `setAttr` on a node.
#[derive(Debug, Clone, PartialEq)]
pub struct AttrEntry {
    pub path: AttrPath,
    /// `-s`: number of elements, when given.
    pub size: Option<usize>,
    pub data: AttrData,
    /// 1-based line in the scene file (0 when unknown).
    pub line: u32,
}

/// A dynamic attribute added with `addAttr`.
#[derive(Debug, Clone, PartialEq)]
pub struct AddedAttr {
    /// `-sn`
    pub short: Option<String>,
    /// `-ln`
    pub long: Option<String>,
    /// All flags as written, keyed by their short names (`at`, `dt`, `p`, ...).
    pub flags: Vec<(String, Vec<Value>)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    /// The node's own name with its namespace, e.g. `pCube1Shape` or
    /// `char:body`. Not a DAG path; see [`NodeGraph::path`].
    pub name: String,
    pub node_type: String,
    /// DAG parent (transforms and shapes). `None` for DG nodes and DAG roots.
    pub parent: Option<NodeId>,
    /// More DAG parents of an instanced node (`parent -add`).
    pub instance_parents: Vec<NodeId>,
    /// DAG children, including instanced ones.
    pub children: Vec<NodeId>,
    /// `rename -uid`
    pub uid: Option<String>,
    /// A Maya default node (`:time1`, `:initialShadingGroup`, ...) that the
    /// scene refers to without creating it.
    pub implicit: bool,
    /// `setAttr` values in file order.
    pub attrs: Vec<AttrEntry>,
    pub added_attrs: Vec<AddedAttr>,
}

impl Node {
    fn new(name: String, node_type: String) -> Self {
        Self {
            name,
            node_type,
            parent: None,
            instance_parents: Vec::new(),
            children: Vec::new(),
            uid: None,
            implicit: false,
            attrs: Vec::new(),
            added_attrs: Vec::new(),
        }
    }

    /// The last value set on exactly `path` (e.g. `.cuvs`, `uvst[0].uvsn`),
    /// or `None`. Long names of built-in and added attributes are accepted.
    pub fn attr(&self, path: &str) -> Option<&AttrData> {
        let path = self.parse_path(path)?;
        self.attrs
            .iter()
            .rev()
            .find(|e| e.path == path)
            .map(|e| &e.data)
    }

    /// The entries that set elements of the multi attribute `path`, in file
    /// order: `.vt` gives the entries for `.vt[0:7]`, `.vt[8]`, ...
    pub fn elements<'a>(&'a self, path: &str) -> impl Iterator<Item = &'a AttrEntry> + 'a {
        let base = self.parse_path(path).map(|p| p.without_last_index());
        self.attrs.iter().filter(move |e| {
            e.path.last_index().is_some() && Some(e.path.without_last_index()) == base
        })
    }

    /// Parses `path`, also turning long names of added attributes into their
    /// short names.
    fn parse_path(&self, path: &str) -> Option<AttrPath> {
        let mut path = AttrPath::parse(path).ok()?;
        for segment in &mut path.segments {
            if let Some(short) = self
                .added_attrs
                .iter()
                .find(|a| a.long.as_deref() == Some(segment.name.as_str()))
                .and_then(|a| a.short.clone())
            {
                segment.name = short;
            }
        }
        Some(path)
    }
}

/// A node and one of its attributes: `pCube1Shape.iog[0]`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Plug {
    pub node: NodeId,
    pub attr: AttrPath,
}

/// `connectAttr source destination`.
#[derive(Debug, Clone, PartialEq)]
pub struct Connection {
    pub source: Plug,
    pub destination: Plug,
    /// 1-based line in the scene file (0 when unknown).
    pub line: u32,
}

/// Scene-wide settings written outside the nodes.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SceneInfo {
    /// e.g. `2026`
    pub maya_version: Option<String>,
    /// `currentUnit -l`, e.g. `centimeter`
    pub linear_unit: Option<String>,
    /// `currentUnit -a`, e.g. `degree`
    pub angle_unit: Option<String>,
    /// `currentUnit -t`, e.g. `film`
    pub time_unit: Option<String>,
    /// `fileInfo` pairs in file order.
    pub file_info: Vec<(String, String)>,
    /// `requires` plug-ins and versions.
    pub requires: Vec<(String, String)>,
    /// `file -r` references, those in referenced files included (ADR 0024).
    pub references: Vec<FileReference>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FileReference {
    pub path: String,
    /// `-ns`
    pub namespace: Option<String>,
    /// `-rfn`
    pub reference_node: Option<String>,
    /// The file that was read. `None` when it was not.
    pub file: Option<std::path::PathBuf>,
    /// `currentUnit -l` and `-t` of that file.
    pub linear_unit: Option<String>,
    pub time_unit: Option<String>,
}

/// Why [`NodeGraph::find`] found no single node.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FindError {
    NotFound(String),
    /// Several nodes match; a longer DAG path is needed.
    Ambiguous(String),
}

impl fmt::Display for FindError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound(name) => write!(f, "no node named {name:?}"),
            Self::Ambiguous(name) => write!(f, "more than one node is named {name:?}"),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct NodeGraph {
    nodes: Vec<Node>,
    /// Node name -> nodes with that name (DAG nodes may share a name under
    /// different parents).
    by_name: HashMap<String, Vec<NodeId>>,
    connections: Vec<Connection>,
    /// Per node, the positions in `connections` of those into and out of it.
    incoming: Vec<Vec<usize>>,
    outgoing: Vec<Vec<usize>>,
    /// For each multi attribute with connected elements, one past the last.
    next_index: HashMap<(NodeId, AttrPath), u32>,
    pub info: SceneInfo,
}

impl NodeGraph {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a node. A leading `:` (the root namespace) is dropped from `name`.
    pub fn add_node(&mut self, name: &str, node_type: &str, parent: Option<NodeId>) -> NodeId {
        let name = strip_root_namespace(name).to_string();
        let id = NodeId(self.nodes.len());
        self.by_name.entry(name.clone()).or_default().push(id);
        let mut node = Node::new(name, node_type.to_string());
        node.parent = parent;
        self.nodes.push(node);
        self.incoming.push(Vec::new());
        self.outgoing.push(Vec::new());
        if let Some(parent) = parent {
            self.nodes[parent.0].children.push(id);
        }
        id
    }

    /// Adds a Maya default node that the scene uses without creating it, with
    /// its type from [`default_node_type`].
    pub fn add_implicit_node(&mut self, name: &str) -> NodeId {
        let name = strip_root_namespace(name);
        let id = self.add_node(name, default_node_type(name).unwrap_or("unknown"), None);
        self.nodes[id.0].implicit = true;
        id
    }

    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    pub fn node(&self, id: NodeId) -> &Node {
        &self.nodes[id.0]
    }

    pub fn node_mut(&mut self, id: NodeId) -> &mut Node {
        &mut self.nodes[id.0]
    }

    /// All nodes in creation order.
    pub fn nodes(&self) -> impl Iterator<Item = (NodeId, &Node)> {
        self.nodes.iter().enumerate().map(|(i, n)| (NodeId(i), n))
    }

    /// Nodes of type `node_type` in creation order.
    pub fn nodes_of_type<'a>(&'a self, node_type: &'a str) -> impl Iterator<Item = NodeId> + 'a {
        self.nodes()
            .filter(move |(_, n)| n.node_type == node_type)
            .map(|(id, _)| id)
    }

    /// Nodes without a DAG parent: DAG roots and DG nodes.
    pub fn roots(&self) -> impl Iterator<Item = NodeId> + '_ {
        self.nodes()
            .filter(|(_, n)| n.parent.is_none())
            .map(|(id, _)| id)
    }

    /// Finds a node by name, as `.ma` commands write it: `pCube1`,
    /// `char:body`, `:time1` (root namespace), or a DAG path such as
    /// `|group1|pCube1` (absolute) or `group1|pCube1` (partial).
    pub fn find(&self, name: &str) -> Result<NodeId, FindError> {
        let not_found = || FindError::NotFound(name.to_string());
        let absolute = name.starts_with('|');
        let parts: Vec<&str> = name
            .split('|')
            .filter(|p| !p.is_empty())
            .map(strip_root_namespace)
            .collect();
        let (last, ancestors) = parts.split_last().ok_or_else(not_found)?;
        let candidates = self.by_name.get(*last).ok_or_else(not_found)?;
        let matches: Vec<NodeId> = candidates
            .iter()
            .copied()
            .filter(|&id| self.ancestors_match(id, ancestors, absolute))
            .collect();
        match matches.as_slice() {
            [] => Err(not_found()),
            [id] => Ok(*id),
            _ => Err(FindError::Ambiguous(name.to_string())),
        }
    }

    /// Whether a chain of parents of `id` (primary or instance parents),
    /// nearest first, is `ancestors` reversed (and nothing more when
    /// `absolute`).
    fn ancestors_match(&self, id: NodeId, ancestors: &[&str], absolute: bool) -> bool {
        // All nodes that the part of the path read so far can mean.
        let mut level = vec![id];
        for expected in ancestors.iter().rev() {
            level = level
                .iter()
                .flat_map(|&n| self.parents(n))
                .filter(|&p| self.node(p).name == *expected)
                .collect();
            level.sort_unstable();
            level.dedup();
        }
        level
            .iter()
            .any(|&n| !absolute || self.parents(n).next().is_none())
    }

    /// The primary parent, then the instance parents.
    pub fn parents(&self, id: NodeId) -> impl Iterator<Item = NodeId> + '_ {
        let node = self.node(id);
        node.parent
            .into_iter()
            .chain(node.instance_parents.iter().copied())
    }

    /// The full DAG path, e.g. `|pCube1|pCube1Shape`. For DG nodes it is
    /// just the name.
    pub fn path(&self, id: NodeId) -> String {
        let node = self.node(id);
        if node.parent.is_none() && node.children.is_empty() && !is_dag_type(&node.node_type) {
            return node.name.clone();
        }
        let mut names = Vec::new();
        let mut next = Some(id);
        while let Some(id) = next {
            let node = self.node(id);
            names.push(node.name.as_str());
            next = node.parent;
        }
        names.iter().rev().flat_map(|name| ["|", name]).collect()
    }

    /// Fails when `parent` is `child` or below it: the DAG has no cycles.
    fn check_cycle(&self, child: NodeId, parent: NodeId) -> Result<(), String> {
        // Nothing is below a node without children.
        if child != parent && self.node(child).children.is_empty() {
            return Ok(());
        }
        let mut seen = HashSet::new();
        let mut stack = vec![parent];
        while let Some(id) = stack.pop() {
            if id == child {
                return Err(format!(
                    "{:?} cannot be parented below itself (to {:?})",
                    self.node(child).name,
                    self.node(parent).name
                ));
            }
            if seen.insert(id) {
                stack.extend(self.parents(id));
            }
        }
        Ok(())
    }

    /// Moves `child` under `parent`, or to the world with `None`. Fails, and
    /// changes nothing, when that would make a cycle.
    pub fn set_parent(&mut self, child: NodeId, parent: Option<NodeId>) -> Result<(), String> {
        if let Some(parent) = parent {
            self.check_cycle(child, parent)?;
            // It was an instance there and is now the node itself.
            let instances = &mut self.nodes[child.0].instance_parents;
            if let Some(i) = instances.iter().position(|&p| p == parent) {
                instances.remove(i);
                self.nodes[parent.0].children.retain(|&c| c != child);
            }
        }
        if let Some(old) = self.nodes[child.0].parent {
            self.nodes[old.0].children.retain(|&c| c != child);
        }
        self.nodes[child.0].parent = parent;
        if let Some(parent) = parent {
            self.nodes[parent.0].children.push(child);
        }
        Ok(())
    }

    /// Adds `parent` as another DAG parent of `child` (`parent -add`, an
    /// instance). Fails, and changes nothing, when that would make a cycle.
    pub fn add_instance_parent(&mut self, child: NodeId, parent: NodeId) -> Result<(), String> {
        if self.parents(child).any(|p| p == parent) {
            return Ok(());
        }
        self.check_cycle(child, parent)?;
        self.nodes[child.0].instance_parents.push(parent);
        self.nodes[parent.0].children.push(child);
        Ok(())
    }

    pub fn rename(&mut self, id: NodeId, new_name: &str) {
        let new_name = strip_root_namespace(new_name).to_string();
        let old = std::mem::replace(&mut self.nodes[id.0].name, new_name.clone());
        if let Some(ids) = self.by_name.get_mut(&old) {
            ids.retain(|&i| i != id);
            if ids.is_empty() {
                self.by_name.remove(&old);
            }
        }
        self.by_name.entry(new_name).or_default().push(id);
    }

    pub fn connect(&mut self, source: Plug, destination: Plug, line: u32) {
        self.connections.push(Connection {
            source,
            destination,
            line,
        });
        self.index_connection(self.connections.len() - 1);
    }

    fn index_connection(&mut self, i: usize) {
        let Connection {
            source,
            destination,
            ..
        } = &self.connections[i];
        self.outgoing[source.node.0].push(i);
        self.incoming[destination.node.0].push(i);
        if let Some(index) = destination.attr.last_index() {
            let key = (destination.node, destination.attr.without_last_index());
            let next = self.next_index.entry(key).or_default();
            *next = (*next).max(index.end().saturating_add(1));
        }
    }

    /// Removes a connection. An index left out of the paths is the first
    /// element, except at the end of `destination` (`-na`): any element.
    /// Returns whether there was one.
    pub fn disconnect(&mut self, source: &Plug, destination: &Plug) -> bool {
        let same = |a: &Plug, b: &Plug, any_last: bool| {
            let (x, y) = (&a.attr.segments, &b.attr.segments);
            a.node == b.node
                && x.len() == y.len()
                && x.iter().zip(y).enumerate().all(|(i, (p, q))| {
                    let first = Index::One(0);
                    p.name == q.name
                        && (p.index.unwrap_or(first) == q.index.unwrap_or(first)
                            || (any_last && i + 1 == y.len() && q.index.is_none()))
                })
        };
        let found = self.connections.iter().position(|c| {
            same(&c.source, source, false) && same(&c.destination, destination, true)
        });
        if let Some(i) = found {
            self.connections.remove(i);
            self.incoming.iter_mut().for_each(Vec::clear);
            self.outgoing.iter_mut().for_each(Vec::clear);
            self.next_index.clear();
            for i in 0..self.connections.len() {
                self.index_connection(i);
            }
        }
        found.is_some()
    }

    pub fn connections(&self) -> &[Connection] {
        &self.connections
    }

    /// All connections into attributes of `node`, in file order.
    pub fn connections_into(&self, node: NodeId) -> impl Iterator<Item = &Connection> {
        self.incoming[node.0].iter().map(|&i| &self.connections[i])
    }

    /// Connections into `attr` of `node` or into its children / elements
    /// (`iog` also matches `iog[0]` and `iog[0].og[1]`).
    pub fn inputs<'a>(
        &'a self,
        node: NodeId,
        attr: &'a AttrPath,
    ) -> impl Iterator<Item = &'a Connection> + 'a {
        self.connections_into(node)
            .filter(move |c| c.destination.attr.starts_with(attr))
    }

    /// Connections out of `attr` of `node` or out of its children / elements.
    pub fn outputs<'a>(
        &'a self,
        node: NodeId,
        attr: &'a AttrPath,
    ) -> impl Iterator<Item = &'a Connection> + 'a {
        self.outgoing[node.0]
            .iter()
            .map(|&i| &self.connections[i])
            .filter(move |c| c.source.attr.starts_with(attr))
    }

    /// The index `connectAttr -na` uses for the multi attribute `attr` of
    /// `node`: one past the largest element connected so far, or 0.
    pub fn next_available_index(&self, node: NodeId, attr: &AttrPath) -> u32 {
        let key = (node, attr.without_last_index());
        self.next_index.get(&key).copied().unwrap_or(0)
    }
}

fn strip_root_namespace(name: &str) -> &str {
    name.strip_prefix(':').unwrap_or(name)
}

/// Node types that live in the DAG even without a parent or children.
fn is_dag_type(node_type: &str) -> bool {
    matches!(
        node_type,
        "transform" | "joint" | "mesh" | "camera" | "locator" | "nurbsCurve" | "nurbsSurface"
    ) || node_type.ends_with("Light")
}

/// The type of a Maya default node that every scene has, e.g. `time1` ->
/// `time`. Scenes refer to these (as `:time1`) without creating them.
///
/// Only nodes whose type the converter may need are listed; other default
/// nodes get the type `unknown`.
pub fn default_node_type(name: &str) -> Option<&'static str> {
    Some(match name {
        "time1" => "time",
        "initialShadingGroup" | "initialParticleSE" => "shadingEngine",
        "lambert1" => "lambert",
        "standardSurface1" => "standardSurface",
        "particleCloud1" => "particleCloud",
        "defaultLightSet" | "defaultObjectSet" => "objectSet",
        "renderPartition" => "partition",
        "lightLinker1" => "lightLinker",
        "defaultRenderGlobals" => "renderGlobals",
        "defaultResolution" => "resolution",
        "hardwareRenderingGlobals" => "hardwareRenderingGlobals",
        "ikSystem" => "ikSystem",
        "persp" | "top" | "front" | "side" => "transform",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn path(text: &str) -> AttrPath {
        AttrPath::parse(text).unwrap()
    }

    /// |group1|pCube1|pCube1Shape and |pCube1|pCube1Shape
    fn two_cubes() -> (NodeGraph, [NodeId; 5]) {
        let mut g = NodeGraph::new();
        let group = g.add_node("group1", "transform", None);
        let a = g.add_node("pCube1", "transform", Some(group));
        let a_shape = g.add_node("pCube1Shape", "mesh", Some(a));
        let b = g.add_node("pCube1", "transform", None);
        let b_shape = g.add_node("pCube1Shape", "mesh", Some(b));
        (g, [group, a, a_shape, b, b_shape])
    }

    #[test]
    fn find_by_name_and_dag_path() {
        let (g, [group, a, a_shape, b, b_shape]) = two_cubes();
        assert_eq!(g.find("group1"), Ok(group));
        assert_eq!(g.find("|group1"), Ok(group));
        assert_eq!(g.find(":group1"), Ok(group));
        assert_eq!(g.find("|pCube1"), Ok(b));
        assert_eq!(g.find("group1|pCube1"), Ok(a));
        assert_eq!(g.find("|group1|pCube1|pCube1Shape"), Ok(a_shape));
        assert_eq!(g.find("|pCube1|pCube1Shape"), Ok(b_shape));
        assert_eq!(g.find("pCube1"), Err(FindError::Ambiguous("pCube1".into())));
        assert_eq!(
            g.find("pCube1|pCube1Shape"),
            Err(FindError::Ambiguous("pCube1|pCube1Shape".into()))
        );
        assert_eq!(g.find("nope"), Err(FindError::NotFound("nope".into())));
        assert_eq!(
            g.find("|pCube1Shape"),
            Err(FindError::NotFound("|pCube1Shape".into()))
        );
        assert!(g.find("").is_err());
    }

    #[test]
    fn hierarchy_and_paths() {
        let (mut g, [group, a, a_shape, b, _]) = two_cubes();
        assert_eq!(g.path(a_shape), "|group1|pCube1|pCube1Shape");
        assert_eq!(g.node(group).children, vec![a]);
        assert_eq!(g.roots().collect::<Vec<_>>(), vec![group, b]);

        g.set_parent(a, None).unwrap();
        assert!(g.node(group).children.is_empty());
        assert_eq!(g.path(a_shape), "|pCube1|pCube1Shape");

        let time = g.add_implicit_node(":time1");
        assert_eq!(g.path(time), "time1");
        assert_eq!(g.path(group), "|group1");
    }

    #[test]
    fn rename_updates_lookup() {
        let (mut g, [group, ..]) = two_cubes();
        g.rename(group, "root");
        assert_eq!(g.find("root"), Ok(group));
        assert!(g.find("group1").is_err());
        assert_eq!(g.find("|root|pCube1"), Ok(NodeId(1)));
    }

    #[test]
    fn implicit_default_nodes() {
        let mut g = NodeGraph::new();
        let sg = g.add_implicit_node(":initialShadingGroup");
        let other = g.add_implicit_node(":somethingElse");
        assert_eq!(g.node(sg).name, "initialShadingGroup");
        assert_eq!(g.node(sg).node_type, "shadingEngine");
        assert!(g.node(sg).implicit);
        assert_eq!(g.node(other).node_type, "unknown");
        assert_eq!(
            g.nodes_of_type("shadingEngine").collect::<Vec<_>>(),
            vec![sg]
        );
    }

    #[test]
    fn attribute_lookup() {
        let mut g = NodeGraph::new();
        let id = g.add_node("m", "mesh", None);
        let node = g.node_mut(id);
        let entry = |p: &str, data: AttrData| AttrEntry {
            path: path(p),
            size: None,
            data,
            line: 0,
        };
        node.attrs
            .push(entry("cuvs", AttrData::String("map1".into())));
        node.attrs.push(entry(
            "vt[0:1]",
            AttrData::Values(vec![Value::Bare("0".into()); 6]),
        ));
        node.attrs.push(entry("vt[2]", AttrData::Values(vec![])));
        node.attrs.push(entry("vtx", AttrData::Values(vec![])));
        node.attrs
            .push(entry("cuvs", AttrData::String("map2".into())));
        node.added_attrs.push(AddedAttr {
            short: Some("ma".into()),
            long: Some("myAttr".into()),
            flags: vec![],
        });
        node.attrs
            .push(entry("ma", AttrData::Values(vec![Value::Bare("1".into())])));

        let node = g.node(id);
        assert_eq!(node.attr(".cuvs"), Some(&AttrData::String("map2".into())));
        assert_eq!(node.attr(".currentUVSet"), node.attr(".cuvs"));
        assert!(node.attr(".myAttr").is_some());
        assert_eq!(node.attr(".nope"), None);
        assert_eq!(node.attr("bad["), None);
        let elements: Vec<String> = node.elements(".vt").map(|e| e.path.to_string()).collect();
        assert_eq!(elements, vec!["vt[0:1]", "vt[2]"]);
        assert_eq!(node.elements(".vrts").count(), 2);
    }

    #[test]
    fn connections_and_next_available_index() {
        let mut g = NodeGraph::new();
        let shape = g.add_node("s", "mesh", None);
        let sg = g.add_implicit_node(":initialShadingGroup");
        let dsm = path("dsm");
        assert_eq!(g.next_available_index(sg, &dsm), 0);
        g.connect(
            Plug {
                node: shape,
                attr: path("iog[0]"),
            },
            Plug {
                node: sg,
                attr: path("dsm[0]"),
            },
            1,
        );
        g.connect(
            Plug {
                node: shape,
                attr: path("iog[0].og[2]"),
            },
            Plug {
                node: sg,
                attr: path("dsm[3]"),
            },
            2,
        );
        assert_eq!(g.next_available_index(sg, &dsm), 4);
        assert_eq!(g.next_available_index(sg, &path("dsm[0]")), 4);
        assert_eq!(g.inputs(sg, &dsm).count(), 2);
        assert_eq!(g.inputs(sg, &path("dsm[3]")).count(), 1);
        assert_eq!(g.outputs(shape, &path("iog[0]")).count(), 2);
        assert_eq!(g.outputs(shape, &path("iog[0].og")).count(), 1);
        assert_eq!(g.inputs(shape, &path("iog")).count(), 0);
    }
}
