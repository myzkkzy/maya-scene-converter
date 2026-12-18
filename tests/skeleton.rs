//! Joint hierarchies become UsdSkel skeletons (#16, ADR 0020).

mod common;

use glam::{DMat4, DVec3};
use msc::build::{dag, mesh, shading, skin};
use msc::scene::model::{Mesh, Skeleton};
use msc::{ma, scene, usd};

struct Converted {
    graph: scene::graph::NodeGraph,
    skeletons: Vec<Skeleton>,
    meshes: Vec<Mesh>,
    warnings: Vec<String>,
    text: String,
}

fn convert_doc(doc: &ma::Document, out_name: &str) -> Converted {
    let built = scene::from_ma(doc);
    let mut warnings = built.warnings.clone();
    let hierarchy = dag::build_hierarchy(&built.graph, &mut warnings);
    let mut meshes = mesh::build_meshes(&built.graph, &mut warnings);
    let materials = shading::assign_materials(&built.graph, &mut meshes, &mut warnings);
    let skeletons = skin::build_skeletons(&built.graph, &hierarchy, &meshes, &mut warnings);
    skin::bind_skins(&built.graph, &skeletons, &mut meshes, &mut warnings);
    let text = usd::to_usda(&usd::scene_layer(
        &hierarchy,
        &meshes,
        &materials,
        &skeletons,
        &Default::default(),
    ));
    let dir = common::out_dir().join("skeleton");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(out_name), &text).unwrap();
    Converted {
        graph: built.graph,
        skeletons,
        meshes,
        warnings,
        text,
    }
}

fn convert_fixture(name: &str) -> Converted {
    let doc = ma::read(&common::fixture(name)).unwrap();
    convert_doc(&doc, &name.replace(".ma", ".usda"))
}

/// A scene from `body`, after the usual header and the default `top`
/// camera (ADR 0017).
fn convert_text(body: &str, out_name: &str) -> Converted {
    let text = format!(
        "//Maya ASCII 2026 scene\n//Codeset: 65001\nrequires maya \"2026\";\n\
         currentUnit -l centimeter -a degree -t film;\n\
         createNode transform -s -n \"top\";\n\
         \tsetAttr \".t\" -type \"double3\" 0 1000.1 0 ;\n\
         \tsetAttr \".r\" -type \"double3\" -90 0 0 ;\n\
         createNode camera -s -n \"topShape\" -p \"top\";\n{body}"
    );
    convert_doc(&ma::parse(text.as_bytes()).unwrap(), out_name)
}

fn assert_matrix(got: DMat4, expected: DMat4, what: &str) {
    assert!(
        got.abs_diff_eq(expected, 1e-12),
        "{what}:\n{got}\n!=\n{expected}"
    );
}

fn t(x: f64, y: f64, z: f64) -> DMat4 {
    DMat4::from_translation(DVec3::new(x, y, z))
}

fn rz(degrees: f64) -> DMat4 {
    DMat4::from_rotation_z(degrees.to_radians())
}

#[test]
fn two_joints_bind_and_rest_transforms() {
    let c = convert_fixture("two_joints_skin.ma");
    assert!(c.warnings.is_empty(), "{:?}", c.warnings);
    let [skeleton] = c.skeletons.as_slice() else {
        panic!("{:?}", c.skeletons);
    };
    let names: Vec<_> = skeleton.joints.iter().map(|j| j.name.as_str()).collect();
    assert_eq!(names, ["joint1", "joint2"]);
    assert_eq!(skeleton.joints[0].parent, None);
    assert_eq!(skeleton.joints[1].parent, Some(0));

    // Bound with every rotation at 0: the inverse of bindPreMatrix.
    assert_matrix(skeleton.joints[0].bind, t(0.0, 1.0, 0.0), "joint1 bind");
    assert_matrix(
        skeleton.joints[1].bind,
        t(2.0, 1.0, 0.0) * rz(90.0),
        "joint2 bind",
    );
    // Rest: the local matrices in the file (joint1 rotated Z 30;
    // joint2's jointOrient Z 90).
    assert_matrix(
        skeleton.joints[0].rest,
        t(0.0, 1.0, 0.0) * rz(30.0),
        "joint1 rest",
    );
    assert_matrix(
        skeleton.joints[1].rest,
        t(2.0, 0.0, 0.0) * rz(90.0),
        "joint2 rest",
    );

    // The group holding the joints and the skinned mesh is the SkelRoot.
    let character = c.graph.find("character").unwrap();
    assert_eq!(skeleton.skel_root, Some(character));
    assert_eq!(skeleton.skinned, [c.graph.find("bodyShape").unwrap()]);
}

#[test]
fn two_joints_written_as_skel_root_and_skeleton() {
    let c = convert_fixture("two_joints_skin.ma");
    for expected in [
        "def SkelRoot \"character\"",
        "def Skeleton \"joint1\"",
        "uniform token[] joints = [\"joint1\", \"joint1/joint2\"]",
        "uniform matrix4d[] bindTransforms = [( (1, 0, 0, 0), (0, 1, 0, 0), (0, 0, 1, 0), (0, 1, 0, 1) ), ( (0, 1, 0, 0), (-1, 0, 0, 0), (0, 0, 1, 0), (2, 1, 0, 1) )]",
        "def Xform \"body\"",
    ] {
        assert!(c.text.contains(expected), "missing {expected}:\n{}", c.text);
    }
    // The skeleton takes the root joint's place: no Xform for the joints.
    assert!(!c.text.contains("def Xform \"joint"), "{}", c.text);
}

#[test]
fn skeleton_and_mesh_at_the_top_get_a_new_skel_root() {
    let c = convert_text(
        "createNode joint -n \"root\";\n\
         createNode transform -n \"plane\";\n\
         createNode mesh -n \"planeShape\" -p \"plane\";\n\
         createNode mesh -n \"planeShapeOrig\" -p \"plane\";\n\
         \tsetAttr \".io\" yes;\n\
         \tsetAttr -s 3 \".vt[0:2]\"  0 0 0 1 0 0 0 0 -1;\n\
         \tsetAttr -s 3 \".ed[0:2]\"  0 1 0 1 2 0 2 0 0;\n\
         \tsetAttr \".fc[0]\" -type \"polyFaces\" f 3 0 1 2;\n\
         createNode transform -n \"other\";\n\
         createNode mesh -n \"otherShape\" -p \"other\";\n\
         \tsetAttr -s 3 \".vt[0:2]\"  0 0 0 1 0 0 0 0 -1;\n\
         \tsetAttr -s 3 \".ed[0:2]\"  0 1 0 1 2 0 2 0 0;\n\
         \tsetAttr \".fc[0]\" -type \"polyFaces\" f 3 0 1 2;\n\
         createNode skinCluster -n \"skinCluster1\";\n\
         \tsetAttr \".pm[0]\" -type \"matrix\" 1 0 0 0 0 1 0 0 0 0 1 0 0 0 0 1;\n\
         connectAttr \"skinCluster1.og[0]\" \"planeShape.i\";\n\
         connectAttr \"planeShapeOrig.w\" \"skinCluster1.ip[0].ig\";\n\
         connectAttr \"root.wm\" \"skinCluster1.ma[0]\";\n",
        "top_skel_root.usda",
    );
    assert_eq!(c.skeletons[0].skel_root, None);
    // One SkelRoot holds the joint and the skinned mesh; the other mesh
    // stays at the top.
    let skel_root = c.text.find("def SkelRoot \"SkelRoot\"").expect("SkelRoot");
    let skeleton = c.text.find("def Skeleton \"root\"").unwrap();
    let plane = c.text.find("def Xform \"plane\"").unwrap();
    let other = c.text.find("def Xform \"other\"").unwrap();
    assert!(
        skel_root < skeleton && skeleton < plane && plane < other,
        "{}",
        c.text
    );
    assert!(!c.text.contains("defaultPrim"), "{}", c.text);
}

#[test]
fn bind_pose_without_a_skin_cluster() {
    // joint1 has Maya's bindPose matrix; joint2 has none and uses its
    // world matrix.
    let c = convert_text(
        "createNode transform -n \"rig\";\n\
         createNode joint -n \"joint1\" -p \"rig\";\n\
         \tsetAttr \".t\" -type \"double3\" 0 3 0 ;\n\
         \tsetAttr \".bps\" -type \"matrix\" 1 0 0 0 0 1 0 0 0 0 1 0 0 2 0 1;\n\
         createNode joint -n \"joint2\" -p \"joint1\";\n\
         \tsetAttr \".t\" -type \"double3\" 1 0 0 ;\n",
        "bind_pose.usda",
    );
    let skeleton = &c.skeletons[0];
    assert_matrix(skeleton.joints[0].bind, t(0.0, 2.0, 0.0), "bindPose");
    assert_matrix(skeleton.joints[1].bind, t(1.0, 3.0, 0.0), "world");
    // No skinned mesh: the root joint's parent is the SkelRoot.
    assert_eq!(skeleton.skel_root, c.graph.find("rig").ok());
    assert!(c.text.contains("def SkelRoot \"rig\""), "{}", c.text);
    assert!(c.text.contains("defaultPrim = \"rig\""), "{}", c.text);
}

#[test]
fn skin_weights_sum_to_one_per_point() {
    let c = convert_fixture("two_joints_skin.ma");
    let body = c.meshes.iter().find(|m| m.name == "bodyShape").unwrap();
    let skin = body.skin.as_ref().expect("skin");
    assert_eq!(skin.skeleton, c.graph.find("joint1").unwrap());
    assert_eq!(skin.element_size, 2);
    assert_eq!(skin.joint_indices.len(), body.points.len() * 2);
    for (p, weights) in skin.joint_weights.chunks(2).enumerate() {
        let sum: f64 = weights.iter().sum();
        assert!((sum - 1.0).abs() < 1e-12, "point {p}: {weights:?}");
    }
    // x = 0 on joint1, x = 2 half and half, x = 4 on joint2 (heaviest first).
    assert_eq!(skin.joint_indices, [0, 0, 0, 1, 1, 0, 0, 0, 0, 1, 1, 0]);
    assert_eq!(
        skin.joint_weights,
        [1.0, 0.0, 0.5, 0.5, 1.0, 0.0, 1.0, 0.0, 0.5, 0.5, 1.0, 0.0]
    );
    assert_eq!(skin.geom_bind, DMat4::IDENTITY);
}

#[test]
fn skinned_mesh_is_bound_to_its_skeleton() {
    let c = convert_fixture("two_joints_skin.ma");
    for expected in [
        "prepend apiSchemas = [\"SkelBindingAPI\", \"MaterialBindingAPI\"]",
        "rel skel:skeleton = </character/joint1>",
        "int[] primvars:skel:jointIndices = [0, 0, 0, 1, 1, 0, 0, 0, 0, 1, 1, 0] (\n                elementSize = 2\n                interpolation = \"vertex\"\n            )",
        "float[] primvars:skel:jointWeights = [1, 0, 0.5, 0.5, 1, 0, 1, 0, 0.5, 0.5, 1, 0] (",
        "matrix4d primvars:skel:geomBindTransform = ( (1, 0, 0, 0), (0, 1, 0, 0), (0, 0, 1, 0), (0, 0, 0, 1) )",
    ] {
        assert!(c.text.contains(expected), "missing {expected}:\n{}", c.text);
    }
}

#[test]
fn other_influences_and_missing_weights_are_warnings() {
    // Influence 1 is a plain transform: points 0 and 1 keep joint1's weight,
    // normalized to 1. Point 2 has no weights.
    let c = convert_text(
        "createNode transform -n \"rig\";\n\
         createNode joint -n \"joint1\" -p \"rig\";\n\
         createNode transform -n \"helper\" -p \"rig\";\n\
         createNode transform -n \"tri\" -p \"rig\";\n\
         createNode mesh -n \"triShape\" -p \"tri\";\n\
         createNode mesh -n \"triShapeOrig\" -p \"tri\";\n\
         \tsetAttr \".io\" yes;\n\
         \tsetAttr -s 3 \".vt[0:2]\"  0 0 0 1 0 0 0 0 -1;\n\
         \tsetAttr -s 3 \".ed[0:2]\"  0 1 0 1 2 0 2 0 0;\n\
         \tsetAttr \".fc[0]\" -type \"polyFaces\" f 3 0 1 2;\n\
         createNode skinCluster -n \"skinCluster1\";\n\
         \tsetAttr \".wl[0:1].w\"\n\t\t2 0 0.5 1 0.5\n\t\t2 0 0.25 1 0.75;\n\
         \tsetAttr \".gm\" -type \"matrix\" 1 0 0 0 0 1 0 0 0 0 1 0 0 0 5 1;\n\
         connectAttr \"skinCluster1.og[0]\" \"triShape.i\";\n\
         connectAttr \"triShapeOrig.w\" \"skinCluster1.ip[0].ig\";\n\
         connectAttr \"joint1.wm\" \"skinCluster1.ma[0]\";\n\
         connectAttr \"helper.wm\" \"skinCluster1.ma[1]\";\n",
        "skin_warnings.usda",
    );
    assert_eq!(
        c.warnings,
        [
            "|rig|tri|triShape: influences helper of skinCluster1 are not joints of the skeleton joint1; their weights are dropped",
            "|rig|tri|triShape: 1 of 3 vertices have no weights in skinCluster1; they follow the root joint",
        ]
    );
    let skin = c.meshes[0].skin.as_ref().unwrap();
    assert_eq!(skin.element_size, 1);
    assert_eq!(skin.joint_indices, [0, 0, 0]);
    assert_eq!(skin.joint_weights, [1.0, 1.0, 1.0]);
    assert_matrix(skin.geom_bind, t(0.0, 0.0, 5.0), "geomMatrix");
}
