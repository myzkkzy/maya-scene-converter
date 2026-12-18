//! Checks the hand-written scenes in `tests/fixtures/` (docs/testing.md).
//!
//! Until the parser exists (#7) these tests only check that every fixture is a
//! well-formed Maya ASCII file that the library accepts as input.

mod common;

use msc::{ConvertOptions, Error, InputKind};

#[test]
fn fixtures_exist() {
    let scenes = common::find_scenes(&common::fixtures_dir()).unwrap();
    let names: Vec<_> = scenes
        .iter()
        .filter_map(|p| p.file_name()?.to_str())
        .collect();
    for expected in [
        "cube.ma",
        "empty.ma",
        "face_with_hole.ma",
        "plane.ma",
        "uv_sets.ma",
    ] {
        assert!(
            names.contains(&expected),
            "missing fixture {expected}: {names:?}"
        );
    }
}

#[test]
fn fixtures_are_utf8_maya_ascii_with_header_and_footer() {
    for scene in common::find_scenes(&common::fixtures_dir()).unwrap() {
        let name = scene.file_name().unwrap().to_str().unwrap().to_owned();
        let text =
            std::fs::read_to_string(&scene).unwrap_or_else(|e| panic!("{name} is not UTF-8: {e}"));
        assert!(
            !text.contains('\r'),
            "{name} must use LF line endings (.gitattributes)"
        );
        let mut lines = text.lines();
        assert!(
            lines.next().unwrap_or("").starts_with("//Maya ASCII "),
            "{name}: first line must be the Maya ASCII header"
        );
        assert!(
            text.contains(&format!("//Name: {name}\n")),
            "{name}: //Name: must match the file name"
        );
        assert!(
            text.contains("requires maya "),
            "{name}: missing `requires maya`"
        );
        assert!(
            text.trim_end().ends_with(&format!("// End of {name}")),
            "{name}: must end with `// End of {name}`"
        );
    }
}

#[test]
fn fixtures_are_accepted_as_maya_ascii_input() {
    for scene in common::find_scenes(&common::fixtures_dir()).unwrap() {
        assert_eq!(InputKind::detect(&scene).unwrap(), InputKind::MayaAscii);
        // The conversion itself arrives with #12; the input must not be rejected.
        let err = msc::convert(&scene, &ConvertOptions::default()).unwrap_err();
        assert!(
            matches!(err, Error::NotImplemented(_)),
            "{}: unexpected error {err}",
            scene.display()
        );
    }
}
