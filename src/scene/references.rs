//! Referenced scenes (`file -r`, #26, ADR 0024).
//!
//! A referenced file is read like any scene and its commands are applied to
//! the same graph, with the reference's namespace put in front of the names.
//! The changes that the referencing scene makes to the referenced nodes are
//! the *reference edits*: the `.ed` value of the `reference` node, replayed
//! where that value is set.
//!
//! `-type "dataReferenceEdits"` is not documented. Its layout was read from
//! public scenes: the name of the reference node, then groups of a reference
//! node name, a count and that many edits. An edit is a number and strings:
//!
//! | Edit | Strings |
//! |---|---|
//! | `0` parent | child, parent (empty: the world), flags |
//! | `1` addAttr | node (not quoted), long name, short name, flags |
//! | `2` setAttr | node, attribute, the rest of the `setAttr` command |
//! | `3` disconnectAttr | source, destination, flags |
//! | `5 0` connectAttr | reference node, source, destination, two placeholders, flags |
//! | `5 1`..`5 4` | reference node, plug, placeholder, ... |
//!
//! A connection between a referenced node and another one goes through a
//! placeholder: `5 1`..`5 4` name the referenced plug that
//! `refNode.placeHolderList[n]` stands for, and the referencing scene has a
//! `connectAttr` to or from that element.

use std::path::{Path, PathBuf};
use std::rc::Rc;

use super::attr::Value;
use super::from_ma::{Builder, flag_string};
use super::from_mb;
use super::graph::{AddedAttr, AttrEntry, FileReference, NodeId, Plug};
use crate::ma::{self, AttrData, Command, Flag};
use crate::options::InputKind;
use crate::{mb, texture_files};

pub(super) const EDITS_TYPE: &str = "dataReferenceEdits";

/// The file whose commands are being applied.
#[derive(Debug, Clone, Default)]
pub(super) struct Scope {
    /// Put in front of the file's node names: `char:`, `outer:inner:`, or
    /// `prefix_` for `-rpr`. Empty for the scene itself.
    pub prefix: String,
    /// The file. `None` when references are not followed.
    pub path: Option<PathBuf>,
    /// `path` as the file system names it, to find files that reference
    /// themselves.
    pub canonical: Option<PathBuf>,
    /// Put in front of warnings; empty for the scene itself.
    pub label: String,
}

impl Scope {
    /// `|a|b` of the file as named in the graph: `|char:a|char:b`.
    pub fn name(&self, name: &str) -> String {
        if self.prefix.is_empty() {
            return name.to_string();
        }
        name.split('|')
            .map(|part| match part.strip_prefix(':').unwrap_or(part) {
                "" => String::new(),
                part => format!("{}{part}", self.prefix),
            })
            .collect::<Vec<_>>()
            .join("|")
    }
}

/// A referenced file as commands.
pub(super) struct Loaded {
    doc: ma::Document,
    /// The statements' lines are chunk offsets.
    binary: bool,
}

fn load(path: &Path) -> Result<Loaded, String> {
    let failed = |e: crate::Error| e.to_string();
    match InputKind::from_extension(path) {
        Some(InputKind::MayaAscii) => Ok(Loaded {
            doc: ma::read(path).map_err(failed)?,
            binary: false,
        }),
        Some(InputKind::MayaBinary) => Ok(Loaded {
            doc: from_mb::to_ma(&mb::read(path).map_err(failed)?),
            binary: true,
        }),
        _ => Err("only .ma and .mb files can be read".into()),
    }
}

impl Builder {
    /// `file -rdi`: remembers which references are not loaded. The outermost
    /// scene lists the references of its references too, and comes first.
    pub(super) fn reference_info(&mut self, flags: &[Flag]) {
        if let Some(node) = flag_string(flags, &["rfn"]) {
            let unloaded = flag_string(flags, &["dr"]).is_some_and(|v| v == "1");
            let node = self.scope().name(&node);
            self.unloaded.entry(node).or_insert(unloaded);
        }
    }

    /// `file -r`: applies the commands of the referenced file.
    pub(super) fn reference(&mut self, line: u32, path: &str, flags: &[Flag]) {
        let namespace = flag_string(flags, &["ns"]);
        let node = flag_string(flags, &["rfn"]);
        let index = self.built.graph.info.references.len();
        self.built.graph.info.references.push(FileReference {
            path: path.to_string(),
            namespace: namespace.clone(),
            reference_node: node.clone(),
            file: None,
            linear_unit: None,
            time_unit: None,
        });
        let Some(scene) = self.scope().path.clone() else {
            return;
        };
        let missing = "the reference is not expanded";
        if let Some(node) = &node {
            if self.unloaded.get(&self.scope().name(node)) == Some(&true) {
                self.warn(
                    line,
                    format!("reference {node} ({path}) is unloaded in the scene; {missing}"),
                );
                return;
            }
        }
        match self.references_left {
            0 => return,
            1 => self.warn(
                line,
                format!("too many references; {path} and those after it are not expanded"),
            ),
            _ => {}
        }
        self.references_left -= 1;
        if self.references_left == 0 {
            return;
        }
        // `a.ma{2}`: the same file referenced again.
        let file = match path.rsplit_once('{') {
            Some((file, n)) if n.ends_with('}') => file,
            _ => path,
        };
        let main = self.scopes[0].path.clone().unwrap_or_default();
        let found = [&scene, &main]
            .into_iter()
            .find_map(|s| texture_files::find(file, &texture_files::parent(s)));
        let Some(found) = found else {
            self.warn(line, format!("reference {path} not found; {missing}"));
            return;
        };
        let canonical = found.canonicalize().ok();
        if self.scopes[0].canonical.is_none() {
            self.scopes[0].canonical = main.canonicalize().ok();
        }
        if canonical.is_some() && self.scopes.iter().any(|s| s.canonical == canonical) {
            self.warn(line, format!("reference {path} contains itself; {missing}"));
            return;
        }
        let loaded = match self.files.get(&found) {
            Some(loaded) => loaded.clone(),
            None => match load(&found) {
                Ok(loaded) => {
                    let loaded = Rc::new(loaded);
                    self.files.insert(found.clone(), loaded.clone());
                    loaded
                }
                Err(e) => {
                    self.warn(line, format!("reference {path}: {e}; {missing}"));
                    return;
                }
            },
        };

        let mut prefix = self.scope().prefix.clone();
        if let Some(ns) = namespace.as_deref().map(|ns| ns.trim_matches(':')) {
            if !ns.is_empty() {
                prefix += &format!("{ns}:");
            }
        }
        if let Some(rpr) = flag_string(flags, &["rpr"]).filter(|p| !p.is_empty()) {
            prefix += &format!("{rpr}_");
        }
        log::info!("reference {} as {prefix:?}", found.display());
        let name = found.file_name().unwrap_or_default().to_string_lossy();
        let label = format!("{}{name}: ", self.scope().label);
        self.built
            .warnings
            .extend(loaded.doc.warnings.iter().map(|w| format!("{label}{w}")));
        self.scopes.push(Scope {
            prefix,
            path: Some(found.clone()),
            canonical,
            label,
        });
        let current = self.current.take();
        let unusable = self.unusable.take();
        let first_warning = self.built.warnings.len();
        for statement in &loaded.doc.statements {
            if let Command::CurrentUnit { linear, time, .. } = &statement.command {
                let info = &mut self.built.graph.info.references[index];
                info.linear_unit.clone_from(linear);
                info.time_unit.clone_from(time);
            }
            self.apply(statement.line, &statement.command);
        }
        self.report_unusable();
        self.unusable = unusable;
        self.current = current;
        let scope = self.scopes.pop().expect("pushed above");
        if loaded.binary {
            for w in &mut self.built.warnings[first_warning..] {
                if let Some(message) = w.strip_prefix(&scope.label) {
                    *w = format!("{}{}", scope.label, from_mb::line_to_offset(message));
                }
            }
        }
        self.built.graph.info.references[index].file = Some(found);
        if let Some(node) = node {
            let node = self.scope().name(&node);
            self.expanded_nodes.insert(node);
        }
    }

    /// The `.ed` value of the current `reference` node.
    pub(super) fn reference_edits(&mut self, line: u32, values: &[Value]) {
        let (edits, complete) = parse_edits(values);
        if !complete {
            self.warn(
                line,
                format!(
                    "the reference edits are not understood after the first {}",
                    edits.len()
                ),
            );
        }
        // Edits of nodes that are gone stay in the scene; Maya ignores them.
        let mut failed: Vec<String> = Vec::new();
        for edit in &edits {
            if let Err(e) = self.apply_edit(line, edit) {
                failed.push(e);
            }
        }
        if let Some(first) = failed.first() {
            self.warn(
                line,
                format!(
                    "{} of {} reference edits cannot be applied (the first: {first})",
                    failed.len(),
                    edits.len()
                ),
            );
        }
    }

    fn apply_edit(&mut self, line: u32, edit: &Edit) -> Result<(), String> {
        match edit {
            Edit::Parent { child, parent } => {
                let child = self.find(child)?;
                let parent = match parent.as_str() {
                    "" | "|" => None,
                    parent => Some(self.find(parent)?),
                };
                self.built.graph.set_parent(child, parent)?;
            }
            Edit::AddAttr { node, long, short } => {
                let node = self.find(node)?;
                self.built.graph.node_mut(node).added_attrs.push(AddedAttr {
                    short: Some(short.clone()),
                    long: Some(long.clone()),
                    flags: Vec::new(),
                });
            }
            Edit::SetAttr { node, attr, value } => {
                let node = self.find(node)?;
                let path = self.attr_path(node, attr)?;
                let set = ma::parser::set_attr_from(value).map_err(|e| e.to_string())?;
                // Only flags (` -av`, ` -l on`) or a size: no new value.
                if set.data != AttrData::Values(Vec::new()) {
                    self.set_attr(
                        node,
                        AttrEntry {
                            path,
                            size: set.size,
                            data: set.data,
                            line,
                        },
                    );
                }
            }
            Edit::Disconnect {
                source,
                destination,
            } => {
                let (source, destination) = (self.find_plug(source)?, self.find_plug(destination)?);
                if !self.built.graph.disconnect(&source, &destination) {
                    return Err("nothing to disconnect".into());
                }
            }
            Edit::Connect {
                source,
                destination,
                flags,
            } => {
                let (source, destination) = (self.find_plug(source)?, self.find_plug(destination)?);
                let next = flags.split_whitespace().any(|f| f == "-na");
                self.connect_plugs(line, source, destination, next);
            }
            Edit::Placeholder { plug, placeholder } => {
                let placeholder = self.find_plug(placeholder)?;
                let plug = self.find_plug(plug)?;
                self.placeholders.insert(placeholder, plug);
            }
            Edit::Ignored => {}
        }
        Ok(())
    }

    fn find(&mut self, name: &str) -> Result<NodeId, String> {
        self.lookup(name).map_err(|e| e.to_string())
    }

    fn find_plug(&mut self, text: &str) -> Result<Plug, String> {
        let (node, attr) = text
            .split_once('.')
            .ok_or_else(|| format!("{text:?} is not a node.attribute"))?;
        let node = self.find(node)?;
        Ok(Plug {
            node,
            attr: self.attr_path(node, attr)?,
        })
    }

    /// The plug that `plug` stands for when it is an element of a reference
    /// node's `placeHolderList`. `None` when nothing is known about it: the
    /// reference is not expanded, or its edit could not be applied.
    pub(super) fn follow_placeholder(&self, plug: Plug) -> Option<Plug> {
        let is_placeholder =
            plug.attr.root() == "phl" && self.built.graph.node(plug.node).node_type == "reference";
        if is_placeholder {
            self.placeholders.get(&plug).cloned()
        } else {
            Some(plug)
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Edit {
    Parent {
        child: String,
        parent: String,
    },
    AddAttr {
        node: String,
        long: String,
        short: String,
    },
    SetAttr {
        node: String,
        attr: String,
        value: String,
    },
    Disconnect {
        source: String,
        destination: String,
    },
    Connect {
        source: String,
        destination: String,
        flags: String,
    },
    Placeholder {
        plug: String,
        placeholder: String,
    },
    /// deleteAttr, locks, relationships: no effect on the output.
    Ignored,
}

/// Reads the edits, and whether all of them were understood.
fn parse_edits(values: &[Value]) -> (Vec<Edit>, bool) {
    let mut edits = Vec::new();
    // The first string repeats the name of the reference node.
    let mut rest = values.get(1..).unwrap_or_default();
    while !rest.is_empty() {
        let [Value::Str(_), Value::Bare(count), tail @ ..] = rest else {
            return (edits, false);
        };
        let Ok(count) = count.parse::<usize>() else {
            return (edits, false);
        };
        rest = tail;
        for left in (0..count).rev() {
            match parse_edit(rest, left == 0) {
                Some((edit, tail)) => {
                    edits.push(edit);
                    rest = tail;
                }
                None => return (edits, false),
            }
        }
    }
    (edits, true)
}

/// One edit and the values after it. The number of strings varies, so an
/// edit ends at the next bare number; the `last` one of a group ends before
/// the name and count that start the next group.
fn parse_edit(values: &[Value], last: bool) -> Option<(Edit, &[Value])> {
    let [Value::Bare(kind), rest @ ..] = values else {
        return None;
    };
    let mut rest = rest;
    let mut sub = "";
    let mut fields: Vec<&str> = Vec::new();
    if kind == "5" {
        let [Value::Bare(s), tail @ ..] = rest else {
            return None;
        };
        sub = s;
        rest = tail;
    } else if let ("1", [Value::Bare(node), tail @ ..]) = (kind.as_str(), rest) {
        fields.push(node);
        rest = tail;
    }
    while let [Value::Str(s), tail @ ..] = rest {
        if last && matches!(tail, [Value::Bare(_), ..]) {
            break;
        }
        fields.push(s);
        rest = tail;
    }
    let s = |i: usize| fields.get(i).map(|s| s.to_string());
    let edit = match (kind.as_str(), sub) {
        ("0", _) => Edit::Parent {
            child: s(0)?,
            parent: s(1)?,
        },
        ("1", _) => Edit::AddAttr {
            node: s(0)?,
            long: s(1)?,
            short: s(2)?,
        },
        ("2", _) => Edit::SetAttr {
            node: s(0)?,
            attr: s(1)?,
            value: s(2)?,
        },
        ("3", _) => Edit::Disconnect {
            source: s(0)?,
            destination: s(1)?,
        },
        ("5", "0") => Edit::Connect {
            source: s(1)?,
            destination: s(2)?,
            flags: s(5).unwrap_or_default(),
        },
        ("5", _) => Edit::Placeholder {
            plug: s(1)?,
            placeholder: s(2)?,
        },
        _ => Edit::Ignored,
    };
    Some((edit, rest))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edits(text: &str) -> (Vec<Edit>, bool) {
        let text = format!("setAttr \".ed\" -type \"dataReferenceEdits\" {text};");
        let doc = ma::parse(text.as_bytes()).unwrap();
        let Command::SetAttr(set) = &doc.statements[0].command else {
            panic!()
        };
        let AttrData::Raw { ty, values } = &set.data else {
            panic!()
        };
        assert_eq!(ty, EDITS_TYPE);
        parse_edits(values)
    }

    #[test]
    fn edits_of_every_kind() {
        let (edits, complete) = edits(
            r#"
		"aRN"
		"aRN" 0
		"a:bRN" 1
		2 "|a:b:x" "visibility" " 0"
		"aRN" 9
		0 "|a:x" "|grp" "-s -r "
		1 |a:x|a:y "myLong" "ml" " -ci 1 -at \"double\""
		2 "|a:x" "translate" " -type \"double3\" 1 2 3"
		2 "|a:s" "pt[0:1]" (" -type \"float3\" 0 0 0 1"
		+ " 1 1")
		3 "a:n.o" "|a:x.v" ""
		5 0 "aRN" "a:n.o" "|a:x.v" "aRN.placeHolderList[1]" "aRN.placeHolderList[2]" "-na"
		5 3 "aRN" "|a:x.instObjGroups" "aRN.placeHolderList[3]" "a:SG.dsm"
		9 "|a:x" "visibility"
		5 4 "aRN" "|a:x.translateX" "aRN.placeHolderList[4]" ""
		"a:cRN" 0"#,
        );
        assert!(complete);
        assert_eq!(edits.len(), 10);
        assert_eq!(
            edits[2],
            Edit::AddAttr {
                node: "|a:x|a:y".into(),
                long: "myLong".into(),
                short: "ml".into()
            }
        );
        assert_eq!(
            edits[4],
            Edit::SetAttr {
                node: "|a:s".into(),
                attr: "pt[0:1]".into(),
                value: " -type \"float3\" 0 0 0 1 1 1".into()
            }
        );
        assert_eq!(edits[8], Edit::Ignored);
        assert_eq!(
            edits[9],
            Edit::Placeholder {
                plug: "|a:x.translateX".into(),
                placeholder: "aRN.placeHolderList[4]".into()
            }
        );
    }

    #[test]
    fn unexpected_edits_stop_the_reading() {
        let (edits, complete) = edits(
            r#""aRN" "aRN" 3 2 "|a:x" "visibility" " 0" 2 "|a:x" 2 "|a:x" "visibility" " 1""#,
        );
        assert!(!complete);
        assert_eq!(edits.len(), 1);
    }

    #[test]
    fn mb_files_are_read_too() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("out/references/mb");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("cube.mb"), mb::reader::tests::cube_scene()).unwrap();
        let doc =
            ma::parse(b"//Maya ASCII 2026 scene\nfile -r -ns \"m\" -rfn \"mRN\" \"cube.mb\";\n")
                .unwrap();
        let built = super::super::from_ma_file(&doc, &dir.join("scene.ma"));
        assert!(built.warnings.is_empty(), "{:?}", built.warnings);
        let shape = built.graph.find("m:cube|m:cubeShape").unwrap();
        assert_eq!(built.graph.node(shape).node_type, "mesh");
        // The shading group of every scene has no namespace.
        assert!(built.graph.find("initialShadingGroup").is_ok());
    }

    #[test]
    fn names_get_the_namespace() {
        let scope = Scope {
            prefix: "a:b:".into(),
            ..Scope::default()
        };
        assert_eq!(scope.name("|x|c:y"), "|a:b:x|a:b:c:y");
        assert_eq!(scope.name(":x"), "a:b:x");
        assert_eq!(Scope::default().name("|x|:y"), "|x|:y");
    }
}
