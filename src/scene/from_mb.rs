//! A `.mb` document to the node graph (#22, ADR 0004, ADR 0022): its chunks
//! become the commands a `.ma` file would hold, and [`from_ma()`] builds the
//! graph from them.

use super::from_ma::{Built, from_ma};
use crate::{ma, mb};

/// Builds the node graph of a `.mb` file. Warnings about the commands carry
/// the file offset of the chunk they come from.
pub fn from_mb(doc: &mb::Document) -> Built {
    let ma_doc = to_ma(doc);
    let mut built = from_ma(&ma_doc);
    let mut warnings = ma_doc.warnings;
    warnings.drain(..doc.warnings.len());
    warnings.extend(built.warnings.iter().map(|w| line_to_offset(w)));
    built.warnings = warnings;
    built
}

/// The commands a `.ma` file would hold, with all warnings of the reader.
/// Their lines are chunk offsets.
pub(super) fn to_ma(doc: &mb::Document) -> ma::Document {
    let converted = mb::reader::to_statements(doc);
    let mut warnings = doc.warnings.clone();
    warnings.extend(converted.warnings);
    ma::Document {
        header: ma::Header {
            maya_version: doc.header.maya_version.clone(),
            ..ma::Header::default()
        },
        statements: converted.statements,
        warnings,
    }
}

/// `line N: ...` (the statement's chunk offset) to `offset 0xN: ...`.
pub(super) fn line_to_offset(warning: &str) -> String {
    warning
        .strip_prefix("line ")
        .and_then(|rest| rest.split_once(": "))
        .and_then(|(n, message)| Some(format!("offset {:#x}: {message}", n.parse::<u32>().ok()?)))
        .unwrap_or_else(|| warning.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cube_scene_builds_the_graph() {
        let doc = mb::parse(mb::reader::tests::cube_scene()).unwrap();
        let built = from_mb(&doc);
        assert!(built.warnings.is_empty(), "{:?}", built.warnings);
        let mut warnings = Vec::new();
        let meshes = crate::build::mesh::build_meshes(&built.graph, &mut warnings);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(meshes.len(), 1);
        assert_eq!(meshes[0].points.len(), 8);
        assert_eq!(meshes[0].face_vertex_counts, vec![4; 6]);
        assert_eq!(meshes[0].uv_sets.len(), 1);
        let cube = built.graph.find("cube").unwrap();
        let shape = built.graph.find("cubeShape").unwrap();
        assert_eq!(built.graph.parents(shape).collect::<Vec<_>>(), vec![cube]);
        assert_eq!(built.graph.info.linear_unit.as_deref(), Some("cm"));
        assert_eq!(built.graph.connections().len(), 1);
    }

    #[test]
    fn line_numbers_become_offsets() {
        assert_eq!(
            line_to_offset("line 4096: no node a"),
            "offset 0x1000: no node a"
        );
        assert_eq!(line_to_offset("other"), "other");
    }
}
