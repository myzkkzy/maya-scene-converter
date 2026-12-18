//! The IFF chunk structure of `.mb` files (#21, ADR 0003).
//!
//! A `.mb` file is one group chunk whose form type is `Maya`. Chunks are
//! big-endian and come in two widths, chosen by the root tag:
//!
//! | width | group tags           | header                              | alignment |
//! |-------|----------------------|-------------------------------------|-----------|
//! | 4     | `FOR4` `LIS4` `CAT4` | tag (4), size (4)                   | 4         |
//! | 8     | `FOR8` `LIS8` `CAT8` | tag (4), unused (4), size (8)       | 8         |
//!
//! A group's data is its form type (4 bytes) followed by its children. A data
//! chunk's bytes are padded to the alignment, counted from the start of its
//! data; a group is not padded after its size. Chunks that do not fit in
//! their group stop the reading of that group with a warning, and the reading
//! goes on after the group.

use std::fmt;
use std::ops::Range;

use crate::error::{Error, Result};

/// A four-character chunk tag such as `FOR8` or `VERS`.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Tag(pub [u8; 4]);

impl Tag {
    pub const MAYA: Tag = Tag(*b"Maya");

    /// The tag as text, with bytes outside printable ASCII escaped.
    pub fn as_text(&self) -> String {
        self.0
            .iter()
            .flat_map(|b| b.escape_ascii())
            .map(char::from)
            .collect()
    }
}

impl fmt::Display for Tag {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.as_text())
    }
}

impl fmt::Debug for Tag {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Tag({})", self.as_text())
    }
}

/// Size of the chunk headers and of the alignment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Width {
    /// `FOR4` files (32-bit sizes, 4-byte alignment).
    Four,
    /// `FOR8` files (64-bit sizes, 8-byte alignment), Maya 2014 and later.
    Eight,
}

impl Width {
    fn header_len(self) -> usize {
        match self {
            Self::Four => 8,
            Self::Eight => 16,
        }
    }

    fn alignment(self) -> usize {
        match self {
            Self::Four => 4,
            Self::Eight => 8,
        }
    }
}

/// The three kinds of group chunks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GroupKind {
    /// `FOR4` / `FOR8`: a form, e.g. a node or the file header.
    Form,
    /// `LIS4` / `LIS8`: a list of forms of one type.
    List,
    /// `CAT4` / `CAT8`: a concatenation of chunks.
    Cat,
}

impl GroupKind {
    fn of(tag: Tag, width: Width) -> Option<Self> {
        match (&tag.0, width) {
            (b"FOR4", Width::Four) | (b"FOR8", Width::Eight) => Some(Self::Form),
            (b"LIS4", Width::Four) | (b"LIS8", Width::Eight) => Some(Self::List),
            (b"CAT4", Width::Four) | (b"CAT8", Width::Eight) => Some(Self::Cat),
            _ => None,
        }
    }
}

/// A chunk and, for a group, its children.
#[derive(Debug, Clone, PartialEq)]
pub struct Chunk {
    pub tag: Tag,
    /// Offset of the chunk header in the file.
    pub offset: usize,
    pub body: Body,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Body {
    /// The data of a data chunk, without padding, as a range of the file.
    Data(Range<usize>),
    Group {
        kind: GroupKind,
        form_type: Tag,
        children: Vec<Chunk>,
    },
}

impl Chunk {
    /// The form type of a group chunk.
    pub fn form_type(&self) -> Option<Tag> {
        match &self.body {
            Body::Group { form_type, .. } => Some(*form_type),
            Body::Data(_) => None,
        }
    }

    /// The children of a group chunk (none for a data chunk).
    pub fn children(&self) -> &[Chunk] {
        match &self.body {
            Body::Group { children, .. } => children,
            Body::Data(_) => &[],
        }
    }

    /// The bytes of a data chunk (empty for a group) within `file`.
    pub fn data<'a>(&self, file: &'a [u8]) -> &'a [u8] {
        match &self.body {
            Body::Data(range) => &file[range.clone()],
            Body::Group { .. } => &[],
        }
    }

    /// The first child group with form type `form_type`.
    pub fn find_form(&self, form_type: Tag) -> Option<&Chunk> {
        self.children()
            .iter()
            .find(|c| c.form_type() == Some(form_type))
    }

    /// Visits this chunk and every chunk below it, depth first.
    pub fn walk<'a>(&'a self, visit: &mut impl FnMut(&'a Chunk, usize)) {
        fn go<'a>(chunk: &'a Chunk, depth: usize, visit: &mut impl FnMut(&'a Chunk, usize)) {
            visit(chunk, depth);
            for child in chunk.children() {
                go(child, depth + 1, visit);
            }
        }
        go(self, 0, visit);
    }
}

/// The chunk tree of a `.mb` file.
#[derive(Debug, Clone, PartialEq)]
pub struct Iff {
    pub width: Width,
    /// The `Maya` form that holds the whole file.
    pub root: Chunk,
    /// Chunks that could not be read and were skipped, by file offset.
    pub warnings: Vec<String>,
}

/// Groups nest at most this deep (Maya files nest a few levels).
const MAX_DEPTH: usize = 64;

/// Reads the chunk tree of a `.mb` file. Fails when the file does not start
/// with a `Maya` form; problems further in are warnings.
pub fn parse(bytes: &[u8]) -> Result<Iff> {
    let tag = read_tag(bytes, 0)
        .ok_or_else(|| binary_error(0, "the file is too short for a Maya binary scene"))?;
    let width = match &tag.0 {
        b"FOR4" => Width::Four,
        b"FOR8" => Width::Eight,
        _ => {
            return Err(binary_error(
                0,
                format!("not a Maya binary scene: starts with {tag:?} instead of FOR4 or FOR8"),
            ));
        }
    };
    let mut reader = Reader {
        bytes,
        width,
        warnings: Vec::new(),
    };
    let header = match reader.header(0, bytes.len()) {
        Ok(header) => header,
        Err(_) if bytes.len() >= width.header_len() => {
            // A truncated file: read what is there.
            reader.warnings.push(format!(
                "offset 0: the Maya form is longer than the file ({} bytes); the file \
                 looks truncated and is read up to its end",
                bytes.len()
            ));
            Header {
                data: width.header_len()..bytes.len(),
            }
        }
        Err(message) => return Err(binary_error(0, message)),
    };
    let root = reader
        .group(0, tag, header.data.clone(), 0)
        .map_err(|message| binary_error(0, message))?;
    if root.form_type() != Some(Tag::MAYA) {
        return Err(binary_error(
            0,
            format!(
                "not a Maya binary scene: the form type is {} instead of Maya",
                root.form_type().unwrap_or(Tag(*b"????"))
            ),
        ));
    }
    let end = header.data.end;
    if end < bytes.len() {
        reader.warnings.push(format!(
            "offset {end:#x}: {} bytes after the Maya form are ignored",
            bytes.len() - end
        ));
    }
    Ok(Iff {
        width,
        root,
        warnings: reader.warnings,
    })
}

fn binary_error(offset: usize, message: impl Into<String>) -> Error {
    Error::Binary {
        offset: offset as u64,
        message: message.into(),
    }
}

fn read_tag(bytes: &[u8], at: usize) -> Option<Tag> {
    bytes
        .get(at..at.checked_add(4)?)
        .map(|b| Tag(b.try_into().unwrap()))
}

/// A chunk header: where its data is.
struct Header {
    data: Range<usize>,
}

struct Reader<'a> {
    bytes: &'a [u8],
    width: Width,
    warnings: Vec<String>,
}

impl Reader<'_> {
    /// The header at `at`, whose data must end by `limit`.
    fn header(&self, at: usize, limit: usize) -> std::result::Result<Header, String> {
        let header_len = self.width.header_len();
        let start = at + header_len;
        if start > limit {
            return Err(format!(
                "a chunk header needs {header_len} bytes but only {} are left",
                limit - at
            ));
        }
        let size = match self.width {
            Width::Four => {
                u32::from_be_bytes(self.bytes[at + 4..at + 8].try_into().unwrap()) as u64
            }
            Width::Eight => u64::from_be_bytes(self.bytes[at + 8..at + 16].try_into().unwrap()),
        };
        match usize::try_from(size)
            .ok()
            .and_then(|s| start.checked_add(s))
        {
            Some(end) if end <= limit => Ok(Header { data: start..end }),
            _ => Err(format!(
                "the chunk size {size} goes past the end of its group ({} bytes left)",
                limit - start
            )),
        }
    }

    /// The group chunk at `at` with tag `tag` and data `data`.
    fn group(
        &mut self,
        at: usize,
        tag: Tag,
        data: Range<usize>,
        depth: usize,
    ) -> std::result::Result<Chunk, String> {
        let kind = GroupKind::of(tag, self.width).expect("a group tag");
        let form_type = read_tag(self.bytes, data.start)
            .filter(|_| data.len() >= 4)
            .ok_or_else(|| format!("the {tag} group has no form type"))?;
        let mut children = Vec::new();
        let mut pos = data.start + 4;
        while pos < data.end {
            // Zero bytes too short for a header are padding.
            if data.end - pos < self.width.header_len()
                && self.bytes[pos..data.end].iter().all(|&b| b == 0)
            {
                break;
            }
            match self.chunk(pos, data.end, depth + 1) {
                Ok((chunk, next)) => {
                    children.push(chunk);
                    pos = next;
                }
                Err(message) => {
                    self.warnings.push(format!(
                        "offset {pos:#x}: {message}; the rest of the {tag} {form_type} group \
                         (up to offset {:#x}) is skipped",
                        data.end
                    ));
                    break;
                }
            }
        }
        Ok(Chunk {
            tag,
            offset: at,
            body: Body::Group {
                kind,
                form_type,
                children,
            },
        })
    }

    /// The chunk at `at` within a group ending at `limit`, and where the next
    /// chunk starts.
    fn chunk(
        &mut self,
        at: usize,
        limit: usize,
        depth: usize,
    ) -> std::result::Result<(Chunk, usize), String> {
        let header = self.header(at, limit)?;
        let tag = read_tag(self.bytes, at).expect("checked by header");
        if GroupKind::of(tag, self.width).is_some() {
            if depth > MAX_DEPTH {
                return Err(format!("groups nest deeper than {MAX_DEPTH} levels"));
            }
            let end = header.data.end;
            let chunk = self.group(at, tag, header.data, depth)?;
            return Ok((chunk, end));
        }
        let data = header.data;
        let padded = data.start + data.len().next_multiple_of(self.width.alignment());
        let chunk = Chunk {
            tag,
            offset: at,
            body: Body::Data(data),
        };
        // The last chunk may end without its padding.
        Ok((chunk, padded.min(limit)))
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Builds chunks of either width for tests.
    pub(crate) enum Build {
        Data(&'static [u8; 4], Vec<u8>),
        Group(&'static [u8; 4], &'static [u8; 4], Vec<Build>),
    }

    impl Build {
        pub(crate) fn bytes(&self, width: Width) -> Vec<u8> {
            let (tag, body, pad) = match self {
                Build::Data(tag, data) => (**tag, data.clone(), true),
                Build::Group(kind, form_type, children) => {
                    let mut tag = **kind;
                    tag[3] = if width == Width::Four { b'4' } else { b'8' };
                    let mut body = form_type.to_vec();
                    for child in children {
                        body.extend(child.bytes(width));
                    }
                    (tag, body, false)
                }
            };
            let mut out = tag.to_vec();
            match width {
                Width::Four => out.extend((body.len() as u32).to_be_bytes()),
                Width::Eight => {
                    out.extend([0xAB; 4]);
                    out.extend((body.len() as u64).to_be_bytes());
                }
            }
            out.extend(&body);
            if pad {
                let padded = body.len().next_multiple_of(width.alignment());
                out.resize(out.len() + padded - body.len(), 0);
            }
            out
        }
    }

    fn sample() -> Build {
        use Build::*;
        Group(
            b"FOR_",
            b"Maya",
            vec![
                Group(
                    b"FOR_",
                    b"HEAD",
                    vec![
                        Data(b"VERS", b"2026".to_vec()),
                        Data(b"CHNG", b"abcde".to_vec()),
                    ],
                ),
                Group(
                    b"LIS_",
                    b"XFRM",
                    vec![Group(
                        b"FOR_",
                        b"XFRM",
                        vec![
                            Data(b"CREA", b"top\0".to_vec()),
                            Data(b"DBLE", vec![1, 2, 3]),
                        ],
                    )],
                ),
                Data(b"TAIL", vec![9; 7]),
            ],
        )
    }

    fn tags(iff: &Iff) -> Vec<(usize, String)> {
        let mut out = Vec::new();
        iff.root.walk(&mut |c, depth| {
            let name = match c.form_type() {
                Some(form) => format!("{}:{form}", c.tag),
                None => c.tag.to_string(),
            };
            out.push((depth, name));
        });
        out
    }

    #[test]
    fn both_widths_are_read_to_the_end() {
        for (width, w) in [(Width::Four, '4'), (Width::Eight, '8')] {
            let bytes = sample().bytes(width);
            let iff = parse(&bytes).unwrap();
            assert_eq!(iff.width, width);
            assert!(iff.warnings.is_empty(), "{:?}", iff.warnings);
            let expected: Vec<(usize, String)> = [
                (0, format!("FOR{w}:Maya")),
                (1, format!("FOR{w}:HEAD")),
                (2, "VERS".into()),
                (2, "CHNG".into()),
                (1, format!("LIS{w}:XFRM")),
                (2, format!("FOR{w}:XFRM")),
                (3, "CREA".into()),
                (3, "DBLE".into()),
                (1, "TAIL".into()),
            ]
            .into();
            assert_eq!(tags(&iff), expected);
            let head = iff.root.find_form(Tag(*b"HEAD")).unwrap();
            assert_eq!(head.children()[0].data(&bytes), b"2026");
            assert_eq!(head.children()[1].data(&bytes), b"abcde");
            let tail = iff.root.children().last().unwrap();
            assert_eq!(tail.data(&bytes), [9; 7]);
        }
    }

    #[test]
    fn an_overrunning_chunk_skips_the_rest_of_its_group() {
        let mut bytes = sample().bytes(Width::Eight);
        // VERS is at 0x28 (root header 16, form type 4, HEAD header 16, HEAD
        // form type 4); make its size larger than HEAD.
        assert_eq!(&bytes[0x28..0x2c], b"VERS");
        bytes[0x30..0x38].copy_from_slice(&1000u64.to_be_bytes());
        let iff = parse(&bytes).unwrap();
        assert_eq!(iff.warnings.len(), 1, "{:?}", iff.warnings);
        assert!(
            iff.warnings[0].starts_with("offset 0x28: the chunk size 1000 goes past"),
            "{}",
            iff.warnings[0]
        );
        let head = iff.root.find_form(Tag(*b"HEAD")).unwrap();
        assert!(head.children().is_empty());
        // The groups after HEAD are still read.
        assert_eq!(tags(&iff).len(), 7);
    }

    #[test]
    fn a_missing_last_padding_is_accepted() {
        let mut bytes = sample().bytes(Width::Eight);
        // TAIL has 7 bytes and 1 byte of padding at the very end.
        bytes.pop();
        let size = (bytes.len() - 16) as u64;
        bytes[8..16].copy_from_slice(&size.to_be_bytes());
        let iff = parse(&bytes).unwrap();
        assert!(iff.warnings.is_empty(), "{:?}", iff.warnings);
        assert_eq!(tags(&iff).len(), 9);
    }

    #[test]
    fn trailing_bytes_are_a_warning() {
        let mut bytes = sample().bytes(Width::Four);
        bytes.extend([0; 3]);
        let iff = parse(&bytes).unwrap();
        assert_eq!(iff.warnings.len(), 1);
        assert!(iff.warnings[0].contains("3 bytes after the Maya form"));
    }

    #[test]
    fn other_files_are_errors() {
        for (bytes, expected) in [
            (b"FOR".to_vec(), "too short"),
            (
                b"//Maya ASCII 2026 scene\n".to_vec(),
                "starts with Tag(//Ma)",
            ),
            (
                Build::Group(b"FOR_", b"ILBM", vec![]).bytes(Width::Four),
                "form type is ILBM",
            ),
        ] {
            let err = parse(&bytes).unwrap_err().to_string();
            assert!(err.contains(expected), "{err}");
        }
    }

    #[test]
    fn a_truncated_file_is_read_up_to_its_end() {
        let full = sample().bytes(Width::Four);
        // HEAD is 8 + 32 bytes from offset 12; cut inside the XFRM list after it.
        let mut bytes = full.clone();
        bytes.truncate(60);
        let iff = parse(&bytes).unwrap();
        assert_eq!(iff.warnings.len(), 2, "{:?}", iff.warnings);
        assert!(iff.warnings[0].contains("looks truncated"));
        assert!(
            iff.warnings[1].starts_with("offset 0x34: the chunk size"),
            "{}",
            iff.warnings[1]
        );
        let head = iff.root.find_form(Tag(*b"HEAD")).unwrap();
        assert_eq!(head.children().len(), 2);
        assert_eq!(iff.root.children().len(), 1);
    }

    #[test]
    fn tags_are_printable() {
        assert_eq!(Tag(*b"FOR8").to_string(), "FOR8");
        assert_eq!(Tag([b'A', 0, 0xff, b'Z']).to_string(), "A\\x00\\xffZ");
    }
}
