//! Builds a [`NodeGraph`] from the commands of a `.ma` file.
//!
//! The commands are replayed in file order the way Maya does when it opens
//! the file: `createNode` and `select` choose the current node, and
//! `setAttr` / `addAttr` / `rename -uid` apply to it.

use super::attr::{AttrPath, Index, Value, short_name_on};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use super::graph::{AddedAttr, AttrEntry, FindError, NodeGraph, NodeId, Plug};
use super::references::{EDITS_TYPE, Loaded, Scope};
use crate::find_files::FileFinder;
use crate::ma::{AttrData, Command, Document, Flag};

/// The graph and the problems found while building it (unknown nodes, bad
/// attribute paths, ...). Each warning starts with `line N:`.
#[derive(Debug, Clone, Default)]
pub struct Built {
    pub graph: NodeGraph,
    pub warnings: Vec<String>,
}

/// Builds the node graph of `doc`. Commands that cannot be applied are
/// skipped with a warning; building never fails. References are recorded but
/// not read; see [`from_ma_file`].
pub fn from_ma(doc: &Document) -> Built {
    build(doc, None)
}

/// Like [`from_ma`] for the file at `path`, with the contents of the files it
/// references (ADR 0024). References that cannot be read are warnings.
pub fn from_ma_file(doc: &Document, path: &Path) -> Built {
    build(doc, Some(path.to_path_buf()))
}

fn build(doc: &Document, path: Option<PathBuf>) -> Built {
    let mut b = Builder {
        built: Built::default(),
        current: None,
        scopes: vec![Scope {
            path,
            ..Scope::default()
        }],
        shared: HashSet::new(),
        unloaded: HashMap::new(),
        expanded_nodes: HashSet::new(),
        files: HashMap::new(),
        finder: FileFinder::default(),
        placeholders: HashMap::new(),
        references_left: MAX_REFERENCES,
        unusable: None,
    };
    b.built.graph.info.maya_version = doc.header.maya_version.clone();
    for statement in &doc.statements {
        b.apply(statement.line, &statement.command);
    }
    b.report_unusable();
    b.built
}

/// Files expanded for one scene at most. Files that each reference the next
/// one several times would otherwise never end.
const MAX_REFERENCES: usize = 10_000;

/// Numbers of the current file that cannot be used.
pub(super) struct Unusable {
    /// The first one.
    line: u32,
    plug: String,
    count: usize,
}

pub(super) struct Builder {
    pub(super) built: Built,
    /// The node `setAttr ".x"` applies to.
    pub(super) current: Option<NodeId>,
    /// The scene, then the referenced files being applied, innermost last.
    pub(super) scopes: Vec<Scope>,
    /// `createNode -s`: nodes that every scene has, without a namespace.
    shared: HashSet<NodeId>,
    /// Reference nodes and whether their reference is unloaded.
    pub(super) unloaded: HashMap<String, bool>,
    /// Names of the reference nodes whose files were read.
    pub(super) expanded_nodes: HashSet<String>,
    /// Referenced files read so far.
    pub(super) files: HashMap<PathBuf, Rc<Loaded>>,
    pub(super) finder: FileFinder,
    /// Elements of `placeHolderList` and the plugs they stand for.
    pub(super) placeholders: HashMap<Plug, Plug>,
    /// How many more references may be expanded.
    pub(super) references_left: usize,
    pub(super) unusable: Option<Unusable>,
}

impl Builder {
    fn graph(&mut self) -> &mut NodeGraph {
        &mut self.built.graph
    }

    pub(super) fn scope(&self) -> &Scope {
        self.scopes.last().expect("the scene itself")
    }

    pub(super) fn warn(&mut self, line: u32, message: String) {
        let label = &self.scope().label;
        let warning = format!("{label}line {line}: {message}");
        self.built.warnings.push(warning);
    }

    pub(super) fn apply(&mut self, line: u32, command: &Command) {
        match command {
            // The settings of a referenced file do not apply to the scene.
            Command::Requires { .. } | Command::CurrentUnit { .. } | Command::FileInfo { .. }
                if self.scopes.len() > 1 => {}
            Command::Requires {
                plugin, version, ..
            } => self
                .graph()
                .info
                .requires
                .push((plugin.clone(), version.clone())),
            Command::CurrentUnit {
                linear,
                angle,
                time,
            } => {
                let info = &mut self.graph().info;
                if linear.is_some() {
                    info.linear_unit.clone_from(linear);
                }
                if angle.is_some() {
                    info.angle_unit.clone_from(angle);
                }
                if time.is_some() {
                    info.time_unit.clone_from(time);
                }
            }
            Command::FileInfo { key, value } => self
                .graph()
                .info
                .file_info
                .push((key.clone(), value.clone())),
            Command::File {
                path,
                reference,
                flags,
            } => {
                if *reference {
                    self.reference(line, path, flags);
                } else {
                    self.reference_info(flags);
                }
            }
            Command::CreateNode {
                node_type,
                name,
                parent,
                shared,
            } => self.create_node(line, node_type, name.as_deref(), parent.as_deref(), *shared),
            Command::Rename { uid, from, to } => {
                self.rename(line, uid.as_deref(), from.as_deref(), to.as_deref())
            }
            Command::SetAttr(set) => {
                let Some((node, path)) = self.target(line, &set.attr) else {
                    return;
                };
                if let AttrData::Raw { ty, values } = &set.data {
                    // Without the referenced nodes there is nothing to edit.
                    if ty == EDITS_TYPE && self.expanded(node) {
                        self.reference_edits(line, values);
                    }
                }
                self.set_attr(
                    node,
                    AttrEntry {
                        path,
                        size: set.size,
                        data: set.data.clone(),
                        line,
                    },
                );
            }
            Command::AddAttr { flags } => {
                let Some(node) = self.current else {
                    self.warn(line, "addAttr without a current node".into());
                    return;
                };
                self.graph().node_mut(node).added_attrs.push(AddedAttr {
                    short: flag_string(flags, &["sn", "shortName"]),
                    long: flag_string(flags, &["ln", "longName"]),
                    flags: flags.clone(),
                });
            }
            Command::ConnectAttr {
                source,
                destination,
                next_available,
                ..
            } => self.connect(line, source, destination, *next_available),
            Command::Parent {
                children,
                parent,
                flags,
            } => self.parent(line, children, parent.as_deref(), flags),
            Command::Select { names, .. } => {
                // `select -ne :time1;` makes the node current for the
                // following `setAttr`s.
                if let Some(name) = names.last() {
                    self.current = self.resolve(line, name);
                }
            }
            Command::Relationship { .. } => {}
        }
    }

    fn create_node(
        &mut self,
        line: u32,
        node_type: &str,
        name: Option<&str>,
        parent: Option<&str>,
        shared: bool,
    ) {
        if let (true, Some(name)) = (shared, name) {
            if let Ok(existing) = self.graph().find(name) {
                self.shared.insert(existing);
                let node = self.graph().node_mut(existing);
                if node.implicit {
                    node.node_type = node_type.to_string();
                    node.implicit = false;
                }
                self.current = Some(existing);
                return;
            }
        }
        let parent_id = match parent {
            Some(p) => {
                let id = self.resolve(line, p);
                if id.is_none() {
                    self.warn(line, format!("{node_type} node created at the root"));
                }
                id
            }
            None => None,
        };
        let name = match name {
            Some(n) if shared => n.to_string(),
            Some(n) => self.scope().name(n),
            None => self.generated_name(node_type),
        };
        let id = self.graph().add_node(&name, node_type, parent_id);
        if shared {
            self.shared.insert(id);
        }
        self.current = Some(id);
    }

    /// Maya names an unnamed node `<type>1`, `<type>2`, ...
    fn generated_name(&mut self, node_type: &str) -> String {
        (1..)
            .map(|n| self.scope().name(&format!("{node_type}{n}")))
            .find(|n| self.built.graph.find(n).is_err())
            .expect("an unused name exists")
    }

    fn rename(&mut self, line: u32, uid: Option<&str>, from: Option<&str>, to: Option<&str>) {
        let target = match (from, to) {
            (Some(from), Some(_)) => self.resolve(line, from),
            _ => self.current,
        };
        let Some(id) = target else {
            if from.is_none() {
                self.warn(line, "rename without a current node".into());
            }
            return;
        };
        if let Some(to) = to {
            let to = self.scope().name(to);
            self.graph().rename(id, &to);
        }
        if let Some(uid) = uid {
            self.graph().node_mut(id).uid = Some(uid.to_string());
        }
    }

    fn connect(&mut self, line: u32, source: &str, destination: &str, next_available: bool) {
        let (Some(source), Some(destination)) =
            (self.plug(line, source), self.plug(line, destination))
        else {
            return;
        };
        let (Some(source), Some(destination)) = (
            self.follow_placeholder(source),
            self.follow_placeholder(destination),
        ) else {
            return;
        };
        self.connect_plugs(line, source, destination, next_available);
    }

    pub(super) fn connect_plugs(
        &mut self,
        line: u32,
        source: Plug,
        mut destination: Plug,
        next_available: bool,
    ) {
        if next_available {
            let index = self
                .graph()
                .next_available_index(destination.node, &destination.attr);
            destination.attr = destination.attr.with_last_index(Index::One(index));
        }
        self.graph().connect(source, destination, line);
    }

    fn parent(&mut self, line: u32, children: &[String], parent: Option<&str>, flags: &[Flag]) {
        let has = |key: &str| flags.iter().any(|(k, _)| k == key);
        if has("rm") {
            self.warn(line, "`parent -rm` is not supported; skipped".into());
            return;
        }
        let parent_id = match parent {
            Some(p) => match self.resolve(line, p) {
                Some(id) => Some(id),
                None => return,
            },
            None => None,
        };
        for child in children {
            let Some(child_id) = self.resolve(line, child) else {
                continue;
            };
            let parented = match (has("add"), parent_id) {
                // `parent -s -nc -r -add "|a|aShape" "b";`: an instance.
                (true, Some(parent_id)) => self.graph().add_instance_parent(child_id, parent_id),
                (true, None) => Err("`parent -add -w` is not supported".into()),
                (false, _) => self.graph().set_parent(child_id, parent_id),
            };
            if let Err(e) = parented {
                self.warn(line, format!("{e}; skipped"));
            }
        }
    }

    /// The node and attribute of `setAttr ".x"` (current node) or
    /// `setAttr "node.x"`.
    fn target(&mut self, line: u32, attr: &str) -> Option<(NodeId, AttrPath)> {
        let (node, path) = match attr.strip_prefix('.') {
            Some(_) => match self.current {
                Some(node) => (node, attr),
                None => {
                    self.warn(line, format!("setAttr {attr:?} without a current node"));
                    return None;
                }
            },
            None => {
                let plug = self.plug(line, attr)?;
                return Some((plug.node, plug.attr));
            }
        };
        match self.attr_path(node, path) {
            Ok(path) => Some((node, path)),
            Err(e) => {
                self.warn(line, e);
                None
            }
        }
    }

    /// `node.attr[0].child` -> plug. Node names have no `.`, so the first
    /// `.` starts the attribute.
    fn plug(&mut self, line: u32, text: &str) -> Option<Plug> {
        let Some((node, attr)) = text.split_once('.') else {
            self.warn(line, format!("{text:?} is not a node.attribute"));
            return None;
        };
        let node = self.resolve(line, node)?;
        match self.attr_path(node, attr) {
            Ok(attr) => Some(Plug { node, attr }),
            Err(e) => {
                self.warn(line, e);
                None
            }
        }
    }

    /// Finds a node by name. A missing `:name` is a Maya default node and is
    /// created implicitly; anything else that is missing is a warning.
    fn resolve(&mut self, line: u32, name: &str) -> Option<NodeId> {
        match self.lookup(name) {
            Ok(id) => Some(id),
            Err(_) if name.starts_with(':') && !name.contains('|') => {
                Some(self.graph().add_implicit_node(name))
            }
            Err(e) => {
                self.warn(line, e.to_string());
                None
            }
        }
    }
}

impl Builder {
    /// Finds a node by the name the current file uses. In a referenced file
    /// that is a node of the file, or else one that every scene has.
    pub(super) fn lookup(&self, name: &str) -> Result<NodeId, FindError> {
        let graph = &self.built.graph;
        if self.scope().prefix.is_empty() {
            return graph.find(name);
        }
        graph.find(&self.scope().name(name)).or_else(|e| {
            graph
                .find(name)
                .ok()
                .filter(|&id| self.shared.contains(&id) || graph.node(id).implicit)
                .ok_or(match e {
                    FindError::NotFound(_) => FindError::NotFound(name.to_string()),
                    FindError::Ambiguous(_) => FindError::Ambiguous(name.to_string()),
                })
        })
    }

    /// Parses the path of an attribute of `node`, with long names, also those
    /// that depend on the node type, turned into short ones.
    pub(super) fn attr_path(&self, node: NodeId, attr: &str) -> Result<AttrPath, String> {
        let node_type = &self.built.graph.node(node).node_type;
        let mut path = AttrPath::parse(attr)?;
        for segment in &mut path.segments {
            // No long name is shorter.
            if segment.name.len() > 3 {
                segment.name = short_name_on(node_type, &segment.name);
            }
        }
        Ok(path)
    }

    /// Adds a value to `node`. One with numbers that cannot be used is left
    /// out, so that the attribute keeps its earlier or default value; for
    /// elements of multi attributes the reader of each decides.
    pub(super) fn set_attr(&mut self, node: NodeId, entry: AttrEntry) {
        let count = entry.data.unusable_numbers();
        if count > 0 {
            let graph = &self.built.graph;
            let first = self.unusable.get_or_insert_with(|| Unusable {
                line: entry.line,
                plug: format!("{}.{}", graph.node(node).name, entry.path),
                count: 0,
            });
            first.count += count;
            if entry.path.segments.iter().all(|s| s.index.is_none()) {
                return;
            }
        }
        self.graph().node_mut(node).attrs.push(entry);
    }

    /// One warning for all unusable numbers of the current file.
    pub(super) fn report_unusable(&mut self) {
        if let Some(Unusable { line, plug, count }) = self.unusable.take() {
            self.warn(
                line,
                format!(
                    "{plug}: not a number that USD can hold (nan, inf or too large); \
                     ignored ({count} such numbers in the file)"
                ),
            );
        }
    }

    /// Whether the reference of the reference node `node` was read.
    fn expanded(&self, node: NodeId) -> bool {
        let name = &self.built.graph.node(node).name;
        self.expanded_nodes.contains(name)
    }
}

/// The first argument of the last flag named one of `keys`.
pub(super) fn flag_string(flags: &[Flag], keys: &[&str]) -> Option<String> {
    flags
        .iter()
        .rev()
        .find(|(k, _)| keys.contains(&k.as_str()))
        .and_then(|(_, v)| v.first())
        .map(Value::as_str)
        .map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ma;
    use crate::scene::attr::AttrData;

    fn build(text: &str) -> Built {
        from_ma(&ma::parse(text.as_bytes()).unwrap())
    }

    #[test]
    fn creates_nodes_hierarchy_and_attributes() {
        let b = build(
            r#"createNode transform -n "grp";
createNode transform -n "pCube1" -p "grp";
	setAttr ".t" -type "double3" 1 2 3 ;
createNode mesh -n "pCube1Shape" -p "|grp|pCube1";
	setAttr -s 2 ".vt[0:1]" 0 0 0 1 1 1;
	rename -uid "ABC";
"#,
        );
        assert!(b.warnings.is_empty(), "{:?}", b.warnings);
        let g = &b.graph;
        let shape = g.find("pCube1Shape").unwrap();
        assert_eq!(g.path(shape), "|grp|pCube1|pCube1Shape");
        assert_eq!(g.node(shape).node_type, "mesh");
        assert_eq!(g.node(shape).uid.as_deref(), Some("ABC"));
        let entry = g.node(shape).elements(".vt").next().unwrap();
        assert_eq!(entry.size, Some(2));
        assert_eq!(entry.line, 5);
        let cube = g.find("pCube1").unwrap();
        assert_eq!(
            g.node(cube).attr(".translate"),
            Some(&AttrData::Tuple {
                ty: "double3".into(),
                values: vec![1.0, 2.0, 3.0]
            })
        );
    }

    #[test]
    fn select_makes_default_nodes_current() {
        let b = build(
            "select -ne :time1;\n\tsetAttr \".o\" 1;\nselect -ne :initialShadingGroup;\n\tsetAttr \".ro\" yes;\n",
        );
        assert!(b.warnings.is_empty(), "{:?}", b.warnings);
        let time = b.graph.find("time1").unwrap();
        assert!(b.graph.node(time).implicit);
        assert_eq!(b.graph.node(time).node_type, "time");
        assert!(b.graph.node(time).attr(".o").is_some());
        let sg = b.graph.find(":initialShadingGroup").unwrap();
        assert!(b.graph.node(sg).attr(".ro").is_some());
    }

    #[test]
    fn shared_create_node_reuses_the_node() {
        let b = build(
            "select -ne :lambert1;\ncreateNode lambert -s -n \"lambert1\";\n\tsetAttr \".c\" -type \"float3\" 1 0 0;\n",
        );
        assert!(b.warnings.is_empty(), "{:?}", b.warnings);
        assert_eq!(b.graph.len(), 1);
        let node = b.graph.node(b.graph.find("lambert1").unwrap());
        assert!(!node.implicit);
        assert!(node.attr(".c").is_some());
    }

    #[test]
    fn connections_with_next_available() {
        let b = build(
            r#"createNode mesh -n "a";
createNode mesh -n "b";
connectAttr "a.iog" ":initialShadingGroup.dsm" -na;
connectAttr "b.instObjGroups" ":initialShadingGroup.dsm" -na;
connectAttr "a.o" "b.i";
"#,
        );
        assert!(b.warnings.is_empty(), "{:?}", b.warnings);
        let g = &b.graph;
        let c: Vec<String> = g
            .connections()
            .iter()
            .map(|c| {
                format!(
                    "{}.{} -> {}.{}",
                    g.node(c.source.node).name,
                    c.source.attr,
                    g.node(c.destination.node).name,
                    c.destination.attr
                )
            })
            .collect();
        assert_eq!(
            c,
            vec![
                "a.iog -> initialShadingGroup.dsm[0]",
                "b.iog -> initialShadingGroup.dsm[1]",
                "a.o -> b.i",
            ]
        );
    }

    #[test]
    fn parent_and_rename() {
        let b = build(
            r#"createNode transform -n "a";
createNode transform -n "b";
parent "b" "a";
rename "a" "root";
createNode transform -n "c" -p "root|b";
parent -w "c";
"#,
        );
        assert!(b.warnings.is_empty(), "{:?}", b.warnings);
        let g = &b.graph;
        assert_eq!(g.path(g.find("b").unwrap()), "|root|b");
        assert_eq!(g.path(g.find("c").unwrap()), "|c");
    }

    #[test]
    fn unnamed_nodes_get_generated_names() {
        let b = build("createNode transform;\ncreateNode transform;\n");
        assert!(b.graph.find("transform1").is_ok());
        assert!(b.graph.find("transform2").is_ok());
    }

    #[test]
    fn add_attr_on_current_node() {
        let b = build(
            "createNode joint -n \"j\";\n\taddAttr -ci true -sn \"liw\" -ln \"lockInfluenceWeights\" -at \"bool\";\n\tsetAttr \".liw\" yes;\n",
        );
        let node = b.graph.node(b.graph.find("j").unwrap());
        assert_eq!(node.added_attrs[0].short.as_deref(), Some("liw"));
        assert_eq!(
            node.added_attrs[0].long.as_deref(),
            Some("lockInfluenceWeights")
        );
        assert!(node.attr(".lockInfluenceWeights").is_some());
    }

    #[test]
    fn scene_info() {
        let b = build(
            "//Maya ASCII 2026 scene\nrequires maya \"2026\";\ncurrentUnit -l centimeter -a degree -t film;\nfileInfo \"product\" \"Maya 2026\";\nfile -r -ns \"char\" -rfn \"charRN\" \"C:/a.ma\";\n",
        );
        let info = &b.graph.info;
        assert_eq!(info.maya_version.as_deref(), Some("2026"));
        assert_eq!(info.linear_unit.as_deref(), Some("centimeter"));
        assert_eq!(info.angle_unit.as_deref(), Some("degree"));
        assert_eq!(info.time_unit.as_deref(), Some("film"));
        assert_eq!(info.requires, vec![("maya".into(), "2026".into())]);
        assert_eq!(info.file_info, vec![("product".into(), "Maya 2026".into())]);
        assert_eq!(info.references.len(), 1);
        assert_eq!(info.references[0].namespace.as_deref(), Some("char"));
        assert_eq!(info.references[0].reference_node.as_deref(), Some("charRN"));
    }

    #[test]
    fn problems_are_warnings_with_lines() {
        let b = build(
            r#"setAttr ".v" no;
createNode transform -n "a" -p "missing";
connectAttr "a.t" "nope.t";
setAttr "a.bad[" 1;
parent -rm "a" "a";
"#,
        );
        assert_eq!(b.warnings.len(), 6, "{:?}", b.warnings);
        assert!(b.warnings[0].starts_with("line 1: "));
        assert!(b.warnings[1].starts_with("line 2: no node named \"missing\""));
        assert!(b.warnings[2].starts_with("line 2: transform node created at the root"));
        assert!(b.warnings[3].starts_with("line 3: no node named \"nope\""));
        assert!(b.warnings[4].starts_with("line 4: bad attribute path"));
        assert!(b.warnings[5].starts_with("line 5: `parent -rm`"));
        // The node is still created.
        assert!(b.graph.find("|a").is_ok());
    }
}
