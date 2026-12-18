//! The `HEAD` form of a `.mb` file: Maya version, units, fileInfo and
//! required plug-ins (#21).
//!
//! | chunk  | data                                  | `.ma` equivalent         |
//! |--------|---------------------------------------|--------------------------|
//! | `VERS` | Maya version, e.g. `2026`             | `//Maya ASCII 2026 scene` |
//! | `CHNG` | date of the last save                 | `//Last modified:`       |
//! | `LUNI` | linear unit, e.g. `cm`                | `currentUnit -l`         |
//! | `AUNI` | angle unit, e.g. `deg`                | `currentUnit -a`         |
//! | `TUNI` | time unit, e.g. `film`                | `currentUnit -t`         |
//! | `FINF` | key and value, each NUL-terminated    | `fileInfo`               |
//! | `PLUG` | plug-in and version, NUL-terminated   | `requires`               |
//!
//! Strings end at their first NUL. Other chunks (`UVER`, `MADE`, `ICON`,
//! `INFO`, `OBJN`, `INCL`, `TDUR`) hold nothing the conversion uses.

use super::iff::{Chunk, Tag};

/// What the `HEAD` form says about the scene.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Header {
    /// `VERS`, e.g. `2026` or `2025ff03`.
    pub maya_version: Option<String>,
    /// `CHNG`, e.g. `Thu, Apr 09, 2026 11:56:11 AM`.
    pub last_modified: Option<String>,
    /// `LUNI`, e.g. `cm`.
    pub linear_unit: Option<String>,
    /// `AUNI`, e.g. `deg`.
    pub angle_unit: Option<String>,
    /// `TUNI`, e.g. `film`.
    pub time_unit: Option<String>,
    /// `FINF` pairs in file order.
    pub file_info: Vec<(String, String)>,
    /// `PLUG` plug-ins and versions in file order.
    pub requires: Vec<(String, String)>,
}

pub const HEAD: Tag = Tag(*b"HEAD");

/// Chunks of `HEAD` that are known and not needed.
const UNUSED: [&[u8; 4]; 7] = [
    b"UVER", b"MADE", b"ICON", b"INFO", b"OBJN", b"INCL", b"TDUR",
];

/// Reads the `HEAD` form `head` of the file `bytes`.
pub fn read(head: &Chunk, bytes: &[u8], warnings: &mut Vec<String>) -> Header {
    let mut header = Header::default();
    for chunk in head.children() {
        let data = chunk.data(bytes);
        let mut strings = strings(data, chunk, warnings).into_iter();
        let mut first = || strings.next().unwrap_or_default();
        match &chunk.tag.0 {
            b"VERS" => header.maya_version = Some(first()),
            b"CHNG" => header.last_modified = Some(first()),
            b"LUNI" => header.linear_unit = Some(first()),
            b"AUNI" => header.angle_unit = Some(first()),
            b"TUNI" => header.time_unit = Some(first()),
            b"FINF" | b"PLUG" => {
                let key = first();
                let value = first();
                if chunk.tag.0 == *b"FINF" {
                    header.file_info.push((key, value));
                } else {
                    header.requires.push((key, value));
                }
            }
            tag if UNUSED.contains(&tag) => {}
            _ => warnings.push(format!(
                "offset {:#x}: the {} chunk of the file header is not read",
                chunk.offset, chunk.tag
            )),
        }
    }
    header
}

/// The NUL-terminated strings in `data`; a last string without a NUL counts
/// too. Bytes that are not UTF-8 are replaced, with a warning.
fn strings(data: &[u8], chunk: &Chunk, warnings: &mut Vec<String>) -> Vec<String> {
    let data = data.strip_suffix(&[0]).unwrap_or(data);
    data.split(|&b| b == 0)
        .map(|s| match std::str::from_utf8(s) {
            Ok(s) => s.to_string(),
            Err(_) => {
                warnings.push(format!(
                    "offset {:#x}: the {} chunk is not UTF-8; unreadable bytes are replaced",
                    chunk.offset, chunk.tag
                ));
                String::from_utf8_lossy(s).into_owned()
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mb::iff::tests::Build::{self, Data, Group};
    use crate::mb::iff::{Width, parse};

    fn read_head(children: Vec<Build>) -> (Header, Vec<String>) {
        let bytes =
            Group(b"FOR_", b"Maya", vec![Group(b"FOR_", b"HEAD", children)]).bytes(Width::Eight);
        let iff = parse(&bytes).unwrap();
        let mut warnings = Vec::new();
        let header = read(&iff.root.children()[0], &bytes, &mut warnings);
        (header, warnings)
    }

    #[test]
    fn header_chunks_are_read() {
        let (header, warnings) = read_head(vec![
            Data(b"VERS", b"2025ff03".to_vec()),
            Data(b"UVER", b"undef\0".to_vec()),
            Data(b"CHNG", b"Tue, Feb 17, 2026 03:20:08 PM\0".to_vec()),
            Data(b"LUNI", b"cm\0".to_vec()),
            Data(b"TUNI", b"ntscf\0".to_vec()),
            Data(b"AUNI", b"deg\0".to_vec()),
            Data(b"TDUR", 141_120_000u64.to_be_bytes().to_vec()),
            Data(b"FINF", b"product\0Maya 2025\0".to_vec()),
            Data(b"FINF", b"version\x002025\0".to_vec()),
            Data(b"PLUG", b"stereoCamera\x0010.0\0\0".to_vec()),
        ]);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(
            header,
            Header {
                maya_version: Some("2025ff03".into()),
                last_modified: Some("Tue, Feb 17, 2026 03:20:08 PM".into()),
                linear_unit: Some("cm".into()),
                angle_unit: Some("deg".into()),
                time_unit: Some("ntscf".into()),
                file_info: vec![
                    ("product".into(), "Maya 2025".into()),
                    ("version".into(), "2025".into()),
                ],
                requires: vec![("stereoCamera".into(), "10.0".into())],
            }
        );
    }

    #[test]
    fn unknown_and_broken_chunks_are_warnings() {
        let (header, warnings) = read_head(vec![
            Data(b"ZZZZ", b"?".to_vec()),
            Data(b"LUNI", vec![b'c', 0xff, 0]),
        ]);
        assert_eq!(header.linear_unit.as_deref(), Some("c\u{fffd}"));
        assert_eq!(warnings.len(), 2, "{warnings:?}");
        assert!(warnings[0].ends_with("the ZZZZ chunk of the file header is not read"));
        assert!(warnings[1].contains("the LUNI chunk is not UTF-8"));
    }
}
