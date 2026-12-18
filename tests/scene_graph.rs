//! Builds the node graph from the hand-written fixtures (#8).

mod common;

use msc::ma;
use msc::scene::{self, AttrData, AttrPath};

#[test]
fn every_fixture_builds_without_warnings() {
    for path in common::find_scenes(&common::fixtures_dir()).unwrap() {
        let built = scene::from_ma(&ma::read(&path).unwrap());
        assert!(
            built.warnings.is_empty(),
            "{}: {:?}",
            path.display(),
            built.warnings
        );
    }
}

#[test]
fn cube_graph() {
    let built = scene::from_ma(&ma::read(&common::fixture("cube.ma")).unwrap());
    let g = &built.graph;

    // Nodes and hierarchy.
    let cube = g.find("pCube1").unwrap();
    let shape = g.find("|pCube1|pCube1Shape").unwrap();
    assert_eq!(g.node(cube).node_type, "transform");
    assert_eq!(g.node(shape).node_type, "mesh");
    assert_eq!(g.node(shape).parent, Some(cube));
    assert_eq!(g.nodes_of_type("mesh").count(), 1);

    // Attributes, including multi-attribute elements.
    let node = g.node(shape);
    assert_eq!(node.attr(".cuvs"), Some(&AttrData::String("map1".into())));
    assert_eq!(
        node.attr(".uvst[0].uvsn"),
        Some(&AttrData::String("map1".into()))
    );
    let vt: Vec<_> = node.elements(".vt").collect();
    assert_eq!(vt.len(), 1);
    assert_eq!(vt[0].size, Some(8));
    assert_eq!(vt[0].path.last_index().unwrap().count(), 8);
    let uvs = node.elements(".uvst[0].uvsp").next().unwrap();
    let AttrData::Tuple { ty, values } = &uvs.data else {
        panic!("{:?}", uvs.data)
    };
    assert_eq!((ty.as_str(), values.len()), ("float2", 28));
    assert!(matches!(
        node.attr(".fc[0:5]"),
        Some(AttrData::Raw { ty, .. }) if ty == "polyFaces"
    ));

    // Default nodes referenced with `:name`.
    let time = g.find(":time1").unwrap();
    assert!(g.node(time).implicit);
    assert!(g.node(time).attr(".o").is_some());

    // The shape is a member of initialShadingGroup.
    let sg = g.find("initialShadingGroup").unwrap();
    assert_eq!(g.node(sg).node_type, "shadingEngine");
    let members: Vec<_> = g
        .inputs(sg, &AttrPath::parse("dsm").unwrap())
        .map(|c| {
            (
                c.source.node,
                c.source.attr.to_string(),
                c.destination.attr.to_string(),
            )
        })
        .collect();
    assert_eq!(members, vec![(shape, "iog".into(), "dsm[0]".into())]);

    // Scene settings.
    assert_eq!(g.info.linear_unit.as_deref(), Some("centimeter"));
    assert_eq!(g.info.time_unit.as_deref(), Some("film"));
}
