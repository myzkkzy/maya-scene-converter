//! Animation baked per frame into USD time samples and its frame range (#19, #20, ADR 0005).

mod common;

use glam::{DMat4, DVec3};
use msc::FrameRange;
use msc::build::{anim, dag, mesh, shading, skin, units};
use msc::scene::graph::NodeGraph;
use msc::scene::model::Animation;
use msc::{ma, scene, usd};

struct Baked {
    graph: NodeGraph,
    animation: Animation,
    warnings: Vec<String>,
    text: String,
}

fn bake_doc(doc: &ma::Document, range: Option<FrameRange>, out_name: &str) -> Baked {
    let built = scene::from_ma(doc);
    let mut warnings = built.warnings.clone();
    let units = units::scene_units(&built.graph, &mut warnings);
    let hierarchy = dag::build_hierarchy(&built.graph, &mut warnings);
    let mut meshes = mesh::build_meshes(&built.graph, &mut warnings);
    let materials = shading::assign_materials(&built.graph, &mut meshes, &mut warnings);
    let skeletons = skin::build_skeletons(&built.graph, &hierarchy, &meshes, &mut warnings);
    skin::bind_skins(&built.graph, &skeletons, &mut meshes, &mut warnings);
    let animation = anim::bake_animation(&built.graph, &units, range, &mut warnings);
    let mut layer = usd::scene_layer(&hierarchy, &meshes, &materials, &skeletons, &animation);
    usd::set_units(&mut layer, &units);
    let text = usd::to_usda(&layer);
    let dir = common::out_dir().join("bake");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(out_name), &text).unwrap();
    Baked {
        graph: built.graph,
        animation,
        warnings,
        text,
    }
}

fn bake_fixture(range: Option<FrameRange>) -> Baked {
    let doc = ma::read(&common::fixture("two_joints_anim.ma")).unwrap();
    bake_doc(&doc, range, "two_joints_anim.usda")
}

fn node(graph: &NodeGraph, name: &str) -> msc::scene::graph::NodeId {
    graph
        .nodes()
        .find(|(_, n)| n.name == name)
        .unwrap_or_else(|| panic!("no node {name}"))
        .0
}

fn t(x: f64, y: f64, z: f64) -> DMat4 {
    DMat4::from_translation(DVec3::new(x, y, z))
}

fn rz(degrees: f64) -> DMat4 {
    DMat4::from_rotation_z(degrees.to_radians())
}

#[test]
fn frames_follow_the_playback_range() {
    let baked = bake_fixture(None);
    let expected: Vec<f64> = (1..=30).map(f64::from).collect();
    assert_eq!(baked.animation.frames, expected);
    assert!(baked.text.contains("startTimeCode = 1\n"), "{}", baked.text);
    assert!(baked.text.contains("endTimeCode = 30\n"));
    // Past the last key the curves hold their value.
    let character = &baked.animation.locals[&node(&baked.graph, "character")];
    assert!(character[29].abs_diff_eq(t(24.0, 0.0, 0.0), 1e-9));
}

/// The fixture without its `sceneConfigurationScriptNode`, or with `script`
/// in place of its playbackOptions command.
fn fixture_with_playback(script: Option<&str>) -> ma::Document {
    let text = std::fs::read_to_string(common::fixture("two_joints_anim.ma")).unwrap();
    let saved = "playbackOptions -min 1 -max 30 -ast 1 -aet 40 ";
    assert!(text.contains(saved));
    let text = match script {
        Some(script) => text.replace(saved, script),
        None => text
            .lines()
            .filter(|l| !l.contains("sceneConfigurationScriptNode") && !l.contains(saved))
            .collect::<Vec<_>>()
            .join("\n"),
    };
    ma::parse(text.as_bytes()).unwrap()
}

#[test]
fn frames_cover_the_keys_without_a_playback_range() {
    let doc = fixture_with_playback(None);
    let baked = bake_doc(&doc, None, "two_joints_anim_keys.usda");
    let expected: Vec<f64> = (1..=25).map(f64::from).collect();
    assert_eq!(baked.animation.frames, expected);
    assert!(baked.text.contains("endTimeCode = 25\n"), "{}", baked.text);
}

#[test]
fn unreadable_playback_range_falls_back_to_the_keys() {
    let doc = fixture_with_playback(Some("playbackOptions -ast 1 -aet 40"));
    let baked = bake_doc(&doc, None, "two_joints_anim_no_range.usda");
    assert_eq!(baked.animation.frames.len(), 25);
    assert!(
        baked
            .warnings
            .iter()
            .any(|w| w.contains("sceneConfigurationScriptNode has no readable playback range")),
        "{:?}",
        baked.warnings
    );
}

#[test]
fn playback_range_may_start_before_the_keys() {
    let doc = fixture_with_playback(Some("playbackOptions -min -2 -max 3"));
    let baked = bake_doc(&doc, None, "two_joints_anim_early.usda");
    assert_eq!(baked.animation.frames, vec![-2.0, -1.0, 0.0, 1.0, 2.0, 3.0]);
    assert!(
        baked.text.contains("startTimeCode = -2\n"),
        "{}",
        baked.text
    );
    // Before the first key the curves hold their first value.
    let character = &baked.animation.locals[&node(&baked.graph, "character")];
    assert!(character[0].abs_diff_eq(t(0.0, 0.0, 0.0), 1e-9));
}

#[test]
fn animated_locals_per_frame() {
    let baked = bake_fixture(None);
    let locals = &baked.animation.locals;
    assert_eq!(locals.len(), 2, "joint2 and character");
    // Frame 13 (index 12): half way.
    let joint2 = &locals[&node(&baked.graph, "joint2")];
    let expected = t(2.0, 0.0, 0.0) * rz(90.0) * rz(45.0);
    assert!(joint2[12].abs_diff_eq(expected, 1e-9), "{}", joint2[12]);
    let character = &locals[&node(&baked.graph, "character")];
    assert!(character[12].abs_diff_eq(t(12.0, 0.0, 0.0), 1e-9));
    assert!(
        baked
            .warnings
            .iter()
            .any(|w| w.contains("joint1.v is animated by joint1_visibility")),
        "{:?}",
        baked.warnings
    );
}

#[test]
fn transform_gets_time_samples() {
    let baked = bake_fixture(None);
    let text = &baked.text;
    assert!(
        text.contains("matrix4d xformOp:transform.timeSamples = {"),
        "{text}"
    );
    assert!(text.contains("13: ( (1, 0, 0, 0), (0, 1, 0, 0), (0, 0, 1, 0), (12, 0, 0, 1) ),"));
}

#[test]
fn skeleton_gets_a_skel_animation() {
    let baked = bake_fixture(None);
    let text = &baked.text;
    assert!(text.contains("def SkelAnimation \"Animation\""), "{text}");
    assert!(text.contains("rel skel:animationSource = </character/joint1/Animation>"));
    assert!(text.contains("prepend apiSchemas = [\"SkelBindingAPI\"]"));
    assert!(text.contains("uniform token[] joints = [\"joint1\", \"joint1/joint2\"]"));
    // Only joint2 turns: translations and scales do not change.
    assert!(text.contains("quatf[] rotations.timeSamples = {"));
    assert!(text.contains("float3[] translations = [(0, 1, 0), (2, 0, 0)]"));
    assert!(text.contains("half3[] scales = [(1, 1, 1), (1, 1, 1)]"));
    // Frame 25: joint1 keeps Z 30, joint2 Z 90 + jointOrient 90 = 180.
    let half = (15f64.to_radians()).sin() as f32;
    let first = format!("({}, 0, 0, {})", (15f64.to_radians()).cos() as f32, half);
    assert!(
        text.contains(&format!("25: [{first}, (0, 0, 0, 1)],")),
        "{text}"
    );
}

#[test]
fn unchanging_values_have_no_time_samples() {
    let doc = ma::parse(
        b"//Maya ASCII 2026 scene\n//Codeset: 65001\nrequires maya \"2026\";\n\
          currentUnit -l centimeter -a degree -t film;\n\
          createNode transform -s -n \"top\";\n\
          \tsetAttr \".t\" -type \"double3\" 0 1000.1 0 ;\n\
          \tsetAttr \".r\" -type \"double3\" -90 0 0 ;\n\
          createNode camera -s -n \"topShape\" -p \"top\";\n\
          createNode joint -n \"root\";\n\
          createNode animCurveTA -n \"root_rotateZ\";\n\
          \tsetAttr -s 2 \".ktv[0:1]\"  1 10 5 10;\n\
          connectAttr \"root_rotateZ.o\" \"root.rz\";\n",
    )
    .unwrap();
    let baked = bake_doc(&doc, None, "unchanging.usda");
    assert_eq!(baked.animation.frames.len(), 5);
    assert!(!baked.text.contains(".timeSamples"), "{}", baked.text);
    let q = (
        5f64.to_radians().cos() as f32,
        5f64.to_radians().sin() as f32,
    );
    assert!(
        baked
            .text
            .contains(&format!("quatf[] rotations = [({}, 0, 0, {})]", q.0, q.1)),
        "{}",
        baked.text
    );
}

#[test]
fn frame_range_is_used_as_given() {
    let baked = bake_fixture(Some(FrameRange {
        start: 5.0,
        end: 7.0,
    }));
    assert_eq!(baked.animation.frames, vec![5.0, 6.0, 7.0]);
    let character = &baked.animation.locals[&node(&baked.graph, "character")];
    assert!(character[0].abs_diff_eq(t(4.0, 0.0, 0.0), 1e-9));
}
