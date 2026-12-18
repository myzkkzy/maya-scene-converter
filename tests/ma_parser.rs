//! Parses the hand-written fixtures with the `.ma` reader (#7).

mod common;

use msc::ma::{self, AttrData, Command};

#[test]
fn every_fixture_parses_without_errors_or_warnings() {
    for scene in common::find_scenes(&common::fixtures_dir()).unwrap() {
        let doc = ma::read(&scene).unwrap_or_else(|e| panic!("{}: {e}", scene.display()));
        assert!(
            doc.warnings.is_empty(),
            "{}: {:?}",
            scene.display(),
            doc.warnings
        );
        assert_eq!(doc.header.maya_version.as_deref(), Some("2026"));
        assert_eq!(doc.header.encoding, "UTF-8");
    }
}

#[test]
fn empty_scene_has_no_nodes() {
    let doc = ma::read(&common::fixture("empty.ma")).unwrap();
    assert!(
        !doc.statements
            .iter()
            .any(|s| matches!(s.command, Command::CreateNode { .. }))
    );
}

#[test]
fn cube_scene_commands() {
    let doc = ma::read(&common::fixture("cube.ma")).unwrap();
    let commands: Vec<&Command> = doc.statements.iter().map(|s| &s.command).collect();

    let nodes: Vec<(&str, &str, Option<&str>)> = commands
        .iter()
        .filter_map(|c| match c {
            Command::CreateNode {
                node_type,
                name,
                parent,
                ..
            } => Some((
                node_type.as_str(),
                name.as_deref().unwrap_or(""),
                parent.as_deref(),
            )),
            _ => None,
        })
        .collect();
    assert_eq!(
        nodes,
        vec![
            ("transform", "top", None),
            ("camera", "topShape", Some("top")),
            ("transform", "pCube1", None),
            ("mesh", "pCube1Shape", Some("pCube1")),
        ]
    );

    let set_attr = |attr: &str| {
        commands
            .iter()
            .find_map(|c| match c {
                Command::SetAttr(s) if s.attr == attr => Some(s.clone()),
                _ => None,
            })
            .unwrap_or_else(|| panic!("no setAttr {attr}"))
    };

    let vt = set_attr(".vt[0:7]");
    assert_eq!(vt.size, Some(8));
    let AttrData::Values(points) = &vt.data else {
        panic!("{:?}", vt.data)
    };
    assert_eq!(points.len(), 24);
    assert_eq!(points[0].as_f64(), Some(-0.5));

    let uv = set_attr(".uvst[0].uvsp[0:13]");
    assert!(
        matches!(&uv.data, AttrData::Tuple { ty, values } if ty == "float2" && values.len() == 28)
    );

    let faces = set_attr(".fc[0:5]");
    let AttrData::Raw { ty, values } = &faces.data else {
        panic!("{:?}", faces.data)
    };
    assert_eq!(ty, "polyFaces");
    assert_eq!(values.iter().filter(|v| v.as_str() == "f").count(), 6);

    assert!(commands.iter().any(|c| matches!(
        c,
        Command::ConnectAttr { source, destination, next_available: true, .. }
            if source == "pCube1Shape.iog" && destination == ":initialShadingGroup.dsm"
    )));
}
