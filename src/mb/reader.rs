//! `.mb` chunks to the commands a `.ma` file would hold (#22, ADR 0004,
//! ADR 0022), so that [`crate::scene::from_ma()`] builds the same node graph.
//!
//! | chunk                         | `.ma` command                              |
//! |-------------------------------|--------------------------------------------|
//! | `HEAD` `LUNI` `AUNI` `TUNI`   | `currentUnit`                              |
//! | `HEAD` `FINF` / `PLUG`        | `fileInfo` / `requires`                    |
//! | form `XFRM` ... + `CREA`      | `createNode <type> -n name [-p parent] [-s]` |
//! | form `SLCT` + `SLCT`          | `select -ne name`                          |
//! | `DBLE` `DBL3` `FLT2` `STR `...| `setAttr`                                  |
//! | `MESH`                        | `setAttr .vt` / `.ed` / `.fc` / `.uvst`    |
//! | `CONS` `CONN` `CWFL` / `RELA` | `connectAttr` / `relationship`             |
//!
//! The form type of a node form is a four-character code for its node type;
//! [`NODE_TYPES`] lists the codes seen in the public samples (ADR 0012). An
//! attribute chunk holds the attribute name (NUL-terminated), a flag byte,
//! a 32-bit element count when the flag has bit `0x08` (`setAttr -s`), and
//! the values, big-endian. What is not understood is counted and reported in
//! one warning per kind, and logged chunk by chunk at the info level (`-v`)
//! (#23).

use std::collections::BTreeMap;

use super::Document;
use super::iff::{Chunk, Tag};
use crate::ma::{AttrData, Command, SetAttr, Statement, Value};

/// Node type codes and the node types they stand for, as seen in the public
/// samples (docs/testing.md): the default node names (`skinCluster1`,
/// `tweak1`, ...) show the type.
pub const NODE_TYPES: [(&[u8; 4], &str); 29] = [
    (b"DCAM", "camera"),
    (b"DMSH", "mesh"),
    (b"DMTI", "materialInfo"),
    (b"DPLM", "displayLayerManager"),
    (b"DSPL", "displayLayer"),
    (b"FMPT", "tweak"),
    (b"FPOS", "dagPose"),
    (b"FSCL", "skinCluster"),
    (b"GPID", "groupId"),
    (b"GRPP", "groupParts"),
    (b"JOIN", "joint"),
    (b"NCRC", "makeNurbCircle"),
    (b"NCRV", "nurbsCurve"),
    (b"NGEI", "nodeGraphEditorInfo"),
    (b"OBST", "objectSet"),
    (b"PCUB", "polyCube"),
    (b"PMES", "polyPlane"),
    (b"PSDM", "poseInterpolatorManager"),
    (b"PSPH", "polySphere"),
    (b"RLAM", "lambert"),
    (b"RLLK", "lightLinker"),
    (b"RNDL", "renderLayer"),
    (b"RNLM", "renderLayerManager"),
    (b"RPL2", "place2dTexture"),
    (b"RTFT", "file"),
    (b"SCRP", "script"),
    (b"SDML", "shapeEditorManager"),
    (b"SHAD", "shadingEngine"),
    (b"XFRM", "transform"),
];

/// Attribute chunk types that are read.
const READ_TAGS: [&[u8; 4]; 13] = [
    b"FLGS", b"DBLE", b"CMPD", b"DBL2", b"DBL3", b"DBL4", b"FLT2", b"FLT3", b"STR ", b"STR#",
    b"I32#", b"MATR", b"MESH",
];

/// The node type of a type code, if known.
pub fn node_type(code: Tag) -> Option<&'static str> {
    NODE_TYPES
        .iter()
        .find(|(c, _)| **c == code.0)
        .map(|(_, name)| *name)
}

/// The commands of a `.mb` file, with their chunk offsets as line numbers.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Converted {
    pub statements: Vec<Statement>,
    pub warnings: Vec<String>,
}

/// Turns the chunks of `doc` into `.ma` commands.
pub fn to_statements(doc: &Document) -> Converted {
    let mut r = Reader {
        doc,
        out: Converted::default(),
        current: String::new(),
        skipped: BTreeMap::new(),
    };
    r.header();
    for (i, chunk) in doc.iff.root.children().iter().enumerate() {
        match chunk.form_type().map(|t| t.0) {
            // The first HEAD is the file header; a second one at the end
            // only holds counts.
            Some(t) if &t == b"HEAD" && i == 0 => {}
            Some(t) if &t == b"HEAD" => {}
            Some(t) if &t == b"CONS" => r.connections(chunk),
            Some(t) if &t == b"SLCT" => r.select(chunk),
            Some(_) => r.node(chunk),
            None => r.skip(chunk, "data outside of a node"),
        }
    }
    r.report_skipped();
    r.out
}

struct Reader<'a> {
    doc: &'a Document,
    out: Converted,
    /// The node created or selected last.
    current: String,
    /// What was not read, by description.
    skipped: BTreeMap<String, Skipped>,
}

/// Things of one kind that were not read, for one warning.
struct Skipped {
    count: usize,
    /// Offset of the first one.
    first: usize,
    /// The attributes or nodes concerned, without repeats, in file order.
    names: Vec<String>,
}

/// Names listed in one warning; the rest is only counted.
const MAX_NAMES: usize = 8;

impl Reader<'_> {
    fn push(&mut self, chunk: &Chunk, command: Command) {
        self.out.statements.push(Statement {
            line: u32::try_from(chunk.offset).unwrap_or(u32::MAX),
            command,
        });
    }

    /// Counts `chunk` under `kind` for the warning of that kind, and logs it
    /// on its own for `-v`.
    fn count(&mut self, chunk: &Chunk, kind: String, name: Option<String>) {
        let tag = chunk.tag_and_form();
        let reason = kind
            .strip_prefix(&format!("{tag} chunks "))
            .unwrap_or(&kind);
        log::info!(
            "offset {:#x}: {tag} chunk{}{}: {reason}",
            chunk.offset,
            match self.current.as_str() {
                "" => String::new(),
                node => format!(" of node {node}"),
            },
            name.as_ref().map(|n| format!(", {n}")).unwrap_or_default(),
        );
        let entry = self.skipped.entry(kind).or_insert(Skipped {
            count: 0,
            first: chunk.offset,
            names: Vec::new(),
        });
        entry.count += 1;
        if let Some(name) = name.filter(|n| !entry.names.contains(n)) {
            entry.names.push(name);
        }
    }

    /// A chunk that is not read, with its attribute name if it has one.
    fn skip(&mut self, chunk: &Chunk, what: &str) {
        let kind = format!("{} chunks not read ({what})", chunk.tag_and_form());
        let name = attr_label(chunk, self.doc.data(chunk));
        self.count(chunk, kind, name);
    }

    /// A chunk of a known type whose data is not as expected.
    fn unreadable(&mut self, chunk: &Chunk) {
        let kind = format!("{} chunks skipped (unexpected data)", chunk.tag_and_form());
        let name = attr_label(chunk, self.doc.data(chunk));
        self.count(chunk, kind, name);
    }

    fn warn(&mut self, chunk: &Chunk, message: String) {
        self.out
            .warnings
            .push(format!("offset {:#x}: {message}", chunk.offset));
    }

    /// One warning per kind: how many, which attributes or nodes, and where
    /// the first one is.
    fn report_skipped(&mut self) {
        for (kind, skipped) in std::mem::take(&mut self.skipped) {
            let Skipped {
                count,
                first,
                names,
            } = skipped;
            let mut list = names[..names.len().min(MAX_NAMES)].join(", ");
            if names.len() > MAX_NAMES {
                list += &format!(" and {} more", names.len() - MAX_NAMES);
            }
            if !list.is_empty() {
                list = format!(": {list}");
            }
            self.out
                .warnings
                .push(format!("{count} {kind}{list}; first at offset {first:#x}"));
        }
    }

    fn header(&mut self) {
        let h = &self.doc.header;
        let root = &self.doc.iff.root;
        let units = Command::CurrentUnit {
            linear: h.linear_unit.clone(),
            angle: h.angle_unit.clone(),
            time: h.time_unit.clone(),
        };
        let mut commands = vec![units];
        commands.extend(
            h.requires
                .iter()
                .map(|(plugin, version)| Command::Requires {
                    plugin: plugin.clone(),
                    version: version.clone(),
                    node_types: Vec::new(),
                    data_types: Vec::new(),
                }),
        );
        commands.extend(h.file_info.iter().map(|(key, value)| Command::FileInfo {
            key: key.clone(),
            value: value.clone(),
        }));
        for command in commands {
            self.push(root, command);
        }
    }

    /// A node form: `CREA` and its attributes.
    fn node(&mut self, form: &Chunk) {
        let code = form.form_type().expect("a group");
        let children = form.children();
        let Some(crea) = children.first().filter(|c| c.tag.0 == *b"CREA") else {
            self.skip(form, "forms without CREA");
            return;
        };
        let Some(create) = parse_crea(self.doc.data(crea)) else {
            self.unreadable(crea);
            return;
        };
        self.current.clone_from(&create.name);
        let node_type = match node_type(code) {
            Some(t) => t.to_string(),
            None => {
                self.count(
                    form,
                    format!("nodes of unknown type {code} kept without a type"),
                    Some(create.name.clone()),
                );
                format!("mb:{code}")
            }
        };
        self.push(
            crea,
            Command::CreateNode {
                node_type,
                name: Some(create.name),
                parent: create.parent,
                shared: create.shared,
            },
        );
        for chunk in &children[1..] {
            self.attribute(chunk);
        }
    }

    /// A `SLCT` form: `select -ne` of an existing node, then its attributes.
    fn select(&mut self, form: &Chunk) {
        let children = form.children();
        let Some(slct) = children.first().filter(|c| c.tag.0 == *b"SLCT") else {
            self.skip(form, "forms without a SLCT name");
            return;
        };
        let name = c_string(self.doc.data(slct)).0;
        self.current.clone_from(&name);
        self.push(
            slct,
            Command::Select {
                names: vec![name],
                flags: vec![("ne".into(), Vec::new())],
            },
        );
        for chunk in &children[1..] {
            self.attribute(chunk);
        }
    }

    /// An attribute chunk of the current node.
    fn attribute(&mut self, chunk: &Chunk) {
        if chunk.form_type().is_some() {
            self.skip(chunk, "forms inside a node");
            return;
        }
        let skipped = match &chunk.tag.0 {
            b"ATTR" => Some("added attributes"),
            b"NRBC" => Some("NURBS curve data"),
            b"CMP#" => Some("compound arrays"),
            b"DATS" | b"SMTD" => Some("metadata"),
            tag if !READ_TAGS.contains(&tag) => Some("attribute values of an unknown type"),
            _ => None,
        };
        if let Some(what) = skipped {
            self.skip(chunk, what);
            return;
        }
        let data = self.doc.data(chunk);
        let Some(attr) = AttrChunk::parse(data) else {
            self.unreadable(chunk);
            return;
        };
        let tag = &chunk.tag.0;
        let set = |data: AttrData| SetAttr {
            attr: format!(".{}", attr.name),
            size: attr.size,
            flags: Vec::new(),
            data,
        };
        let commands: Vec<SetAttr> = match tag {
            // Only flags (-k, -l, ...), or a size without values.
            b"FLGS" => match attr.size {
                Some(_) if attr.values.is_empty() => vec![set(AttrData::Values(Vec::new()))],
                _ => Vec::new(),
            },
            b"DBLE" | b"CMPD" => match sparse_multi(&attr) {
                Some(entries) => entries,
                None => match numbers::<8>(attr.values, f64::from_be_bytes) {
                    Some(v) if !v.is_empty() || attr.size.is_some() => {
                        vec![set(AttrData::Values(v.iter().map(number).collect()))]
                    }
                    _ => return self.unreadable(chunk),
                },
            },
            b"DBL2" | b"DBL3" | b"DBL4" => match numbers::<8>(attr.values, f64::from_be_bytes) {
                Some(values) => vec![set(AttrData::Tuple {
                    ty: format!("double{}", tag[3] as char),
                    values,
                })],
                None => return self.unreadable(chunk),
            },
            b"FLT2" | b"FLT3" => {
                match numbers::<4>(attr.values, |b| f32::from_be_bytes(b) as f64) {
                    Some(values) => vec![set(AttrData::Tuple {
                        ty: format!("float{}", tag[3] as char),
                        values,
                    })],
                    None => return self.unreadable(chunk),
                }
            }
            b"STR " => vec![set(AttrData::String(c_string(attr.values).0))],
            b"STR#" => match string_array(attr.values) {
                Some(strings) => vec![set(AttrData::StringArray(strings))],
                None => return self.unreadable(chunk),
            },
            b"I32#" => match numbers::<4>(attr.values, |b| i32::from_be_bytes(b) as f64) {
                Some(values) => vec![set(AttrData::NumericArray {
                    ty: "Int32Array".into(),
                    values,
                })],
                None => return self.unreadable(chunk),
            },
            b"MATR" if attr.values.len() == 128 => {
                let v = numbers::<8>(attr.values, f64::from_be_bytes).expect("128 bytes");
                vec![set(AttrData::Matrix(v.try_into().expect("16 values")))]
            }
            b"MATR" => return self.skip(chunk, "matrix \"xform\" values"),
            b"MESH" => match mesh::read(attr.values) {
                Ok(mesh) => {
                    if let Some(rest) = mesh.unread {
                        self.warn(chunk, format!("mesh {}: {rest} are not read", self.current));
                    }
                    mesh.commands
                }
                Err(message) => {
                    self.warn(
                        chunk,
                        format!("mesh {}: the shape is not read: {message}", self.current),
                    );
                    return;
                }
            },
            _ => unreachable!("checked against READ_TAGS"),
        };
        for set in commands {
            self.push(chunk, Command::SetAttr(set));
        }
    }

    /// The `CONS` list: `CONN` forms of `CWFL` (connections) and `RELA`
    /// (relationships).
    fn connections(&mut self, list: &Chunk) {
        self.current.clear();
        for conn in list.children() {
            if conn.form_type().is_none() {
                self.skip(conn, "data in the connection list");
                continue;
            }
            for chunk in conn.children() {
                let data = self.doc.data(chunk);
                match &chunk.tag.0 {
                    b"CWFL" => match parse_cwfl(data) {
                        Some(command) => self.push(chunk, command),
                        None => self.unreadable(chunk),
                    },
                    b"RELA" => match parse_rela(data) {
                        Some(command) => self.push(chunk, command),
                        None => self.unreadable(chunk),
                    },
                    _ => self.skip(chunk, "connection data of an unknown kind"),
                }
            }
        }
    }
}

impl Chunk {
    /// `TAG` or `TAG FORM` for messages.
    fn tag_and_form(&self) -> String {
        match self.form_type() {
            Some(form) => format!("{} {form}", self.tag),
            None => self.tag.to_string(),
        }
    }
}

/// The attribute of an attribute chunk for messages, with element indices
/// left out (`.xm[]`). `None` for chunks that do not start with a name.
fn attr_label(chunk: &Chunk, data: &[u8]) -> Option<String> {
    if matches!(
        &chunk.tag.0,
        b"ATTR" | b"SMTD" | b"CREA" | b"CWFL" | b"RELA"
    ) {
        return None;
    }
    let end = data.iter().position(|&b| b == 0)?;
    let name = std::str::from_utf8(&data[..end]).ok()?;
    if !name.starts_with(|c: char| c.is_ascii_alphabetic())
        || !name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "_.[]:".contains(c))
    {
        return None;
    }
    let mut label = String::from(".");
    let mut inside = false;
    for c in name.chars() {
        inside = inside && c != ']';
        if !inside {
            label.push(c);
        }
        inside = inside || c == '[';
    }
    Some(label)
}

/// A `CREA` chunk: flags, name, parent (when the flags have no `0x80`), and
/// the node's UUID (16 bytes, Maya 2016 and later; not used).
#[derive(Debug, PartialEq)]
struct Crea {
    name: String,
    parent: Option<String>,
    shared: bool,
}

fn parse_crea(data: &[u8]) -> Option<Crea> {
    let (&flags, rest) = data.split_first()?;
    let (name, rest) = c_string(rest);
    if name.is_empty() {
        return None;
    }
    let parent = if flags & 0x80 == 0 && rest.contains(&0) {
        Some(c_string(rest).0).filter(|p| !p.is_empty())
    } else {
        None
    };
    Some(Crea {
        name,
        parent,
        shared: flags & 0x01 != 0,
    })
}

/// `CWFL`: flags (`0x01`: `-na`), source and destination plugs.
fn parse_cwfl(data: &[u8]) -> Option<Command> {
    let (&flags, rest) = data.split_first()?;
    let (source, rest) = c_string(rest);
    let (destination, _) = c_string(rest);
    if source.is_empty() || destination.is_empty() {
        return None;
    }
    Some(Command::ConnectAttr {
        source,
        destination,
        next_available: flags & 0x01 != 0,
        flags: Vec::new(),
    })
}

/// `RELA`: kind, node, a 32-bit count, then that many plugs.
fn parse_rela(data: &[u8]) -> Option<Command> {
    let (kind, rest) = c_string(data);
    let (node, rest) = c_string(rest);
    let count = u32::from_be_bytes(rest.get(..4)?.try_into().ok()?);
    let mut rest = &rest[4..];
    let mut args = vec![node];
    for _ in 0..count {
        if rest.is_empty() {
            return None;
        }
        let (plug, r) = c_string(rest);
        args.push(plug);
        rest = r;
    }
    Some(Command::Relationship { kind, args })
}

/// The parts of an attribute chunk.
#[derive(Debug, PartialEq)]
struct AttrChunk<'a> {
    name: String,
    size: Option<usize>,
    values: &'a [u8],
}

impl<'a> AttrChunk<'a> {
    fn parse(data: &'a [u8]) -> Option<Self> {
        let nul = data.iter().position(|&b| b == 0)?;
        let name = std::str::from_utf8(&data[..nul]).ok()?.to_string();
        if name.is_empty() {
            return None;
        }
        let (&flags, mut values) = data[nul + 1..].split_first()?;
        let mut size = None;
        if flags & 0x08 != 0 {
            size = Some(u32::from_be_bytes(values.get(..4)?.try_into().ok()?) as usize);
            values = &values[4..];
        }
        Some(Self { name, size, values })
    }
}

/// A NUL-terminated string at the start of `data` (all of `data` without a
/// NUL), and the bytes after it.
fn c_string(data: &[u8]) -> (String, &[u8]) {
    let end = data.iter().position(|&b| b == 0).unwrap_or(data.len());
    let s = String::from_utf8_lossy(&data[..end]).into_owned();
    (s, data.get(end + 1..).unwrap_or(&[]))
}

/// `N`-byte big-endian numbers filling `data` exactly.
fn numbers<const N: usize>(data: &[u8], read: impl Fn([u8; N]) -> f64) -> Option<Vec<f64>> {
    if data.len() % N != 0 {
        return None;
    }
    Some(
        data.chunks_exact(N)
            .map(|c| read(c.try_into().unwrap()))
            .collect(),
    )
}

/// A number as `.ma` would write it.
fn number(v: &f64) -> Value {
    Value::Bare(v.to_string())
}

/// `STR#`: a 32-bit count, then NUL-terminated strings.
fn string_array(data: &[u8]) -> Option<Vec<String>> {
    let count = u32::from_be_bytes(data.get(..4)?.try_into().ok()?) as usize;
    let mut rest = &data[4..];
    let mut out = Vec::with_capacity(count.min(rest.len()));
    for _ in 0..count {
        if rest.is_empty() {
            return None;
        }
        let (s, r) = c_string(rest);
        out.push(s);
        rest = r;
    }
    Some(out)
}

/// Values of a multi attribute written without its own index, inside a
/// range of elements, e.g. `.wl[0:381].w` (skin weights): for each element
/// of the range, a 32-bit count and that many (32-bit index, double) pairs.
/// Each pair becomes `setAttr ".wl[i].w[j]" value`.
fn sparse_multi(attr: &AttrChunk) -> Option<Vec<SetAttr>> {
    let (outer, leaf) = attr.name.rsplit_once('.')?;
    if leaf.contains('[') || !outer.ends_with(']') {
        return None;
    }
    let open = outer.rfind('[')?;
    let (prefix, index) = (&outer[..open], &outer[open + 1..outer.len() - 1]);
    let (first, last) = match index.split_once(':') {
        Some((a, b)) => (a.parse::<u32>().ok()?, b.parse::<u32>().ok()?),
        None => {
            let i = index.parse::<u32>().ok()?;
            (i, i)
        }
    };
    let mut rest = attr.values;
    let mut out = Vec::new();
    for element in first..=last {
        let count = u32::from_be_bytes(rest.get(..4)?.try_into().ok()?) as usize;
        rest = &rest[4..];
        for _ in 0..count {
            let pair = rest.get(..12)?;
            let j = u32::from_be_bytes(pair[..4].try_into().unwrap());
            let w = f64::from_be_bytes(pair[4..].try_into().unwrap());
            out.push(SetAttr {
                attr: format!(".{prefix}[{element}].{leaf}[{j}]"),
                size: None,
                flags: Vec::new(),
                data: AttrData::Values(vec![number(&w)]),
            });
            rest = &rest[12..];
        }
    }
    rest.is_empty().then_some(out)
}

/// The `MESH` data chunk: the shape of a mesh.
pub mod mesh {
    use super::{AttrData, SetAttr, Value, c_string, number};

    /// `setAttr` commands for the shape, and a description of the parts
    /// that were not read.
    pub struct Read {
        pub commands: Vec<SetAttr>,
        pub unread: Option<String>,
    }

    struct Cursor<'a> {
        data: &'a [u8],
    }

    impl<'a> Cursor<'a> {
        fn u32(&mut self, what: &str) -> Result<u32, String> {
            let b = self
                .data
                .get(..4)
                .ok_or_else(|| format!("the data ends before the {what}"))?;
            self.data = &self.data[4..];
            Ok(u32::from_be_bytes(b.try_into().unwrap()))
        }

        fn words(&mut self, count: u32, what: &str) -> Result<&'a [u8], String> {
            let len = count as usize * 4;
            let b = self
                .data
                .get(..len)
                .ok_or_else(|| format!("the data ends inside the {what}"))?;
            self.data = &self.data[len..];
            Ok(b)
        }
    }

    fn f32s(b: &[u8]) -> Vec<f64> {
        b.chunks_exact(4)
            .map(|c| f32::from_be_bytes(c.try_into().unwrap()) as f64)
            .collect()
    }

    fn u32s(b: &[u8]) -> Vec<u32> {
        b.chunks_exact(4)
            .map(|c| u32::from_be_bytes(c.try_into().unwrap()))
            .collect()
    }

    fn set(attr: String, size: usize, data: AttrData) -> SetAttr {
        SetAttr {
            attr,
            size: Some(size),
            flags: Vec::new(),
            data,
        }
    }

    const REVERSED: u32 = 0x8000_0000;
    const FACE_END: u32 = 0x4000_0000;
    const INDEX: u32 = 0x1fff_ffff;

    /// Reads the mesh data (ADR 0022):
    /// - vertices: a count of floats, then `x y z` per vertex
    /// - edges: a count of 32-bit words, then `start | hard, end` per edge
    ///   (bit `0x80000000` of `start` marks a hard edge)
    /// - faces: a count, then edge indices around the faces (bit
    ///   `0x80000000`: walked backwards; bit `0x40000000`: last edge of the
    ///   face)
    /// - a 32-bit word (0 in the samples), the number of UV sets, and per
    ///   set a 32-bit word (0), its name, a count of floats with `u v` per
    ///   UV, and a count with one UV index per face corner
    /// - 32-bit words (0 in the samples) for parts not seen yet
    pub fn read(data: &[u8]) -> Result<Read, String> {
        let mut c = Cursor { data };
        let mut commands = Vec::new();
        let mut unread = Vec::new();

        let count = c.u32("vertex count")?;
        if count % 3 != 0 {
            return Err(format!(
                "{count} vertex coordinates are not a multiple of 3"
            ));
        }
        let vertices = f32s(c.words(count, "vertices")?);
        let n = vertices.len() / 3;
        if n > 0 {
            commands.push(set(
                format!(".vt[0:{}]", n - 1),
                n,
                AttrData::Values(vertices.iter().map(number).collect()),
            ));
        }

        let count = c.u32("edge count")?;
        if count % 2 != 0 {
            return Err(format!("{count} edge words are not a multiple of 2"));
        }
        let edges = u32s(c.words(count, "edges")?);
        let n_edges = edges.len() / 2;
        if n_edges > 0 {
            let values = edges
                .chunks_exact(2)
                .flat_map(|e| {
                    let smooth = if e[0] & REVERSED != 0 { 0 } else { 1 };
                    [e[0] & INDEX, e[1] & INDEX, smooth]
                })
                .map(|v| Value::Bare(v.to_string()))
                .collect();
            commands.push(set(
                format!(".ed[0:{}]", n_edges - 1),
                n_edges,
                AttrData::Values(values),
            ));
        }

        let count = c.u32("face count")?;
        let items = u32s(c.words(count, "faces")?);
        let mut faces: Vec<Vec<i64>> = Vec::new();
        let mut face = Vec::new();
        for item in items {
            let edge = (item & INDEX) as i64;
            face.push(if item & REVERSED != 0 {
                -edge - 1
            } else {
                edge
            });
            if item & FACE_END != 0 {
                faces.push(std::mem::take(&mut face));
            }
        }
        if !face.is_empty() {
            return Err("the last face has no end mark".into());
        }

        let mut uv_sets = Vec::new();
        let unknown = c.u32("UV sets")?;
        if unknown != 0 {
            unread.push(format!("a value {unknown} before the UV sets"));
        } else {
            let sets = c.u32("UV set count")?;
            for s in 0..sets {
                let unknown = c.u32("UV set")?;
                if unknown != 0 {
                    unread.push(format!("UV set {s} and after (a value {unknown})"));
                    break;
                }
                let (name, rest) = c_string(c.data);
                c.data = rest;
                let count = c.u32("UV count")?;
                let uvs = f32s(c.words(count, "UVs")?);
                let count = c.u32("UV index count")?;
                let ids = u32s(c.words(count, "UV indices")?);
                uv_sets.push((name, uvs, ids));
            }
            let rest = u32s(&c.data[..c.data.len() / 4 * 4]);
            if rest.iter().any(|&w| w != 0) || c.data.len() % 4 != 0 {
                unread.push(format!(
                    "{} bytes after the UV sets (normals, colors or creases)",
                    c.data.len()
                ));
            }
        }

        // polyFaces: `f n e...` and `mu set n uv...` per face.
        let corners: usize = faces.iter().map(Vec::len).sum();
        let mut values = Vec::new();
        let mut corner = 0;
        for face in &faces {
            values.push(Value::Bare("f".into()));
            values.push(Value::Bare(face.len().to_string()));
            values.extend(face.iter().map(|e| Value::Bare(e.to_string())));
            for (s, (_, _, ids)) in uv_sets.iter().enumerate() {
                if ids.len() != corners {
                    continue;
                }
                values.push(Value::Bare("mu".into()));
                values.push(Value::Bare(s.to_string()));
                values.push(Value::Bare(face.len().to_string()));
                values.extend(
                    ids[corner..corner + face.len()]
                        .iter()
                        .map(|&i| Value::Bare((i as i32).to_string())),
                );
            }
            corner += face.len();
        }
        if !faces.is_empty() {
            commands.push(set(
                format!(".fc[0:{}]", faces.len() - 1),
                faces.len(),
                AttrData::Raw {
                    ty: "polyFaces".into(),
                    values,
                },
            ));
        }
        for (s, (name, uvs, ids)) in uv_sets.iter().enumerate() {
            commands.push(SetAttr {
                attr: format!(".uvst[{s}].uvsn"),
                size: None,
                flags: Vec::new(),
                data: AttrData::String(name.clone()),
            });
            let n = uvs.len() / 2;
            if n > 0 {
                commands.push(set(
                    format!(".uvst[{s}].uvsp[0:{}]", n - 1),
                    n,
                    AttrData::Tuple {
                        ty: "float2".into(),
                        values: uvs.clone(),
                    },
                ));
            }
            if ids.len() != corners {
                unread.push(format!(
                    "UV set {name:?} has {} indices for {corners} face corners",
                    ids.len()
                ));
            }
        }
        Ok(Read {
            commands,
            unread: (!unread.is_empty()).then(|| unread.join("; ")),
        })
    }
}

#[cfg(test)]
pub(crate) mod tests;
