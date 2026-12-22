//! Hostile scenes: broken, huge, contradictory and nonsensical values that
//! Maya would not write but a damaged or generated file may hold.
//!
//! Whatever the input, a conversion must end soon, without a crash, and give
//! either an error message or a well-formed `.usda` (docs/testing.md).

#[path = "common/attack.rs"]
mod attack;
#[path = "common/binary.rs"]
mod binary;
mod common;
#[path = "common/usda.rs"]
mod usda;

use attack::{Limited, Outcome, work_dir};
use binary::{FACE_END, chunk, group, mesh_scene, skinned_scene, square, words};

#[global_allocator]
static ALLOCATOR: Limited = Limited;

#[test]
#[ignore = "run by the other tests in a child process"]
fn child() {
    attack::child();
}

const HEAD: &str = "//Maya ASCII 2026 scene\n//Codeset: 65001\nrequires maya \"2026\";\n\
    currentUnit -l centimeter -a degree -t film;\n\
    createNode transform -s -n \"top\";\n\tsetAttr \".t\" -type \"double3\" 0 1000.1 0;\n";

/// A square `<name>Shape` under a new transform `name`.
fn quad(name: &str) -> String {
    format!(
        "createNode transform -n \"{name}\";\n{}",
        quad_shape(name, name)
    )
}

fn quad_shape(name: &str, parent: &str) -> String {
    format!("createNode mesh -n \"{name}Shape\" -p \"{parent}\";\n{QUAD}")
}

const QUAD: &str = "\tsetAttr -s 4 \".vt[0:3]\" 0 0 0 1 0 0 1 0 -1 0 0 -1;\n\
    \tsetAttr -s 4 \".ed[0:3]\" 0 1 0 1 2 0 2 3 0 3 0 0;\n\
    \tsetAttr -ch 4 \".fc[0]\" -type \"polyFaces\" f 4 0 1 2 3;\n";

/// `quad("q")` skinned to the joints `a` and `a|b`; `weights` is the
/// `setAttr`s of the skinCluster.
fn skinned(weights: &str) -> String {
    format!(
        "createNode joint -n \"a\";\ncreateNode joint -n \"b\" -p \"a\";\n\
         \tsetAttr \".t\" -type \"double3\" 0 2 0;\n\
         createNode transform -n \"q\";\n\
         createNode mesh -n \"qShape\" -p \"q\";\n\
         createNode mesh -n \"qShapeOrig\" -p \"q\";\n\tsetAttr \".io\" yes;\n{QUAD}\
         createNode skinCluster -n \"skin\";\n{weights}\
         connectAttr \"a.wm\" \"skin.ma[0]\";\nconnectAttr \"b.wm\" \"skin.ma[1]\";\n\
         connectAttr \"qShapeOrig.w\" \"skin.ip[0].ig\";\nconnectAttr \"skin.og[0]\" \"qShape.i\";\n"
    )
}

const WEIGHTS: &str = "\tsetAttr -s 4 \".wl[0:3].w\" 1 0 1 1 0 1 1 1 1 1 1 1;\n";

/// `quad("q")` moved in x by a curve with the attributes `curve`.
fn animated(curve: &str) -> String {
    format!(
        "{}createNode animCurveTL -n \"c\";\n{curve}connectAttr \"c.o\" \"q.tx\";\n",
        quad("q")
    )
}

/// Converts `HEAD` and `body`, checks that it ends well, and returns the
/// outcome.
fn attack_with(name: &str, body: &str, frames: Option<&str>) -> Outcome {
    let dir = work_dir(name);
    let scene = dir.join("scene.ma");
    std::fs::write(&scene, format!("{HEAD}{body}")).unwrap();
    survives(&scene, frames)
}

fn attack(name: &str, body: &str) -> Outcome {
    attack_with(name, body, None)
}

fn survives(scene: &std::path::Path, frames: Option<&str>) -> Outcome {
    let outcome = attack::run(scene, frames).unwrap_or_else(|e| panic!("{e}"));
    if let Ok(text) = &outcome.result {
        if let Err(e) = usda::check(text) {
            panic!("bad output: {e}\nwarnings: {:?}", outcome.warnings);
        }
    }
    outcome
}

/// The output of a scene that must convert, read back.
fn layer(outcome: &Outcome) -> usda::Layer {
    match &outcome.result {
        Ok(text) => usda::check(text).unwrap(),
        Err(e) => panic!("not converted: {e}"),
    }
}

fn meshes(outcome: &Outcome) -> usize {
    layer(outcome).of_type("Mesh").len()
}

macro_rules! survive {
    ($($(#[$attr:meta])* $name:ident: $body:expr;)*) => {$(
        #[test]
        $(#[$attr])*
        fn $name() {
            attack(stringify!($name), &$body);
        }
    )*};
}

fn quad_with(from: &str, to: &str) -> String {
    let q = quad("q");
    assert!(q.contains(from), "{from}");
    q.replace(from, to)
}

survive! {
    empty_scene: "";
    // Lexer and parser
    unterminated_string: "createNode transform -n \"a;\n";
    unterminated_comment: "/* createNode transform";
    unterminated_statement: "createNode transform -n \"a\"";
    only_semicolons: ";;;;;";
    string_as_command: "\"createNode\" transform;";
    missing_flag_value: "createNode transform -n;";
    nul_and_control_characters: "createNode transform -n \"a\\u0000\u{0}\u{7f}\";\n\u{1};";
    long_concatenated_string: format!("fileInfo \"a\" \"x\"{};\n", " + \"y\"".repeat(200_000));
    deep_parentheses: format!("select {};\n", "(".repeat(100_000));
    // Faces and arrays
    huge_vertex_index: quad_with(".vt[0:3]", ".vt[4294967290:4294967293]");
    big_vertex_index: quad_with(".vt[0:3]", ".vt[100000000:100000003]");
    huge_tweak_index: format!("{}\tsetAttr \".pt[4294967295]\" -type \"float3\" 1 1 1;\n", quad("q"));
    huge_edge_index: quad_with(".ed[0:3]", ".ed[4294967290:4294967293]");
    huge_uv_index: format!("{}\tsetAttr \".uvst[0].uvsp[4294967295]\" -type \"float2\" 0 0;\n", quad("q"));
    huge_uv_set_index: format!("{}\tsetAttr \".uvst[4294967295].uvsn\" -type \"string\" \"m\";\n", quad("q"));
    huge_key_index: animated("\tsetAttr \".ktv[4294967295]\" 1 1;\n");
    huge_face_count: quad_with("f 4 0 1 2 3", "f 9223372036854775807 0 1 2 3");
    negative_face_count: quad_with("f 4 0 1 2 3", "f -4 0 1 2 3");
    smallest_edge_number: quad_with("f 4 0 1 2 3", "f 4 -9223372036854775808 1 2 3");
    huge_uv_count: quad_with("f 4 0 1 2 3", "f 4 0 1 2 3 mu 0 9223372036854775807 1");
    negative_uv_set: quad_with("f 4 0 1 2 3", "f 4 0 1 2 3 mu -1 4 0 1 2 3");
    face_with_two_edges: quad_with("f 4 0 1 2 3", "f 2 0 1");
    face_that_is_not_closed: quad_with("f 4 0 1 2 3", "f 3 0 1 2");
    face_of_one_edge_back_and_forth: quad_with("f 4 0 1 2 3", "f 4 0 -1 0 -1");
    hole_before_a_face: quad_with("f 4 0 1 2 3", "h 4 0 1 2 3");
    hole_equal_to_the_face: quad_with("f 4 0 1 2 3", "f 4 0 1 2 3 h 4 0 1 2 3");
    many_equal_holes: quad_with("f 4 0 1 2 3", &format!("f 4 0 1 2 3{}", " h 4 0 1 2 3".repeat(200)));
    negative_edge_vertex: quad_with(" 0 1 0 1 2 0", " -1 1 0 1 2 0");
    all_vertices_in_one_place: quad_with("0 0 0 1 0 0 1 0 -1 0 0 -1", "0 0 0 0 0 0 0 0 0 0 0 0");
    missing_uvs: quad_with("f 4 0 1 2 3", "f 4 0 1 2 3 mu 0 4 5 6 7 8")
        + "\tsetAttr \".uvst[0].uvsp[0]\" -type \"float2\" 0 0;\n";
    unmapped_uvs: quad_with("f 4 0 1 2 3", "f 4 0 1 2 3 mu 0 4 -1 -1 -1 -1")
        + "\tsetAttr \".uvst[0].uvsp[0]\" -type \"float2\" 0 0;\n";
    // Numbers
    nan_vertex: quad_with("0 0 0 1 0 0", "nan 0 0 1 0 0");
    windows_nan_vertex: quad_with("0 0 0 1 0 0", "-1.#IND 0 0 1 0 0");
    infinite_vertex: quad_with("0 0 0 1 0 0", "inf 0 0 1 0 0");
    vertex_beyond_f32: quad_with("0 0 0 1 0 0", "1e300 0 0 1 0 0");
    nan_translate: format!("{}setAttr \"q.t\" -type \"double3\" nan 0 0;\n", quad("q"));
    huge_scale: format!("{}setAttr \"q.s\" -type \"double3\" 1e308 1e308 1e308;\nsetAttr \"q.sh\" -type \"double3\" 1e308 1e308 1e308;\n", quad("q"));
    nan_uv: quad_with("f 4 0 1 2 3", "f 4 0 1 2 3 mu 0 4 0 0 0 0")
        + "\tsetAttr \".uvst[0].uvsp[0]\" -type \"float2\" nan inf;\n";
    nan_rotate_order: format!("{}setAttr \"q.ro\" nan;\n", quad("q"));
    nan_color: format!("{}createNode lambert -n \"m\";\n\tsetAttr \".c\" -type \"float3\" nan inf 1e300;\n\
        createNode shadingEngine -n \"sg\";\nconnectAttr \"m.oc\" \"sg.ss\";\nconnectAttr \"qShape.iog\" \"sg.dsm\" -na;\n", quad("q"));
    // Hierarchy
    node_under_itself: format!("{}parent \"q\" \"q\";\n", quad("q"));
    parents_in_a_ring: format!("{}{}parent \"a\" \"b\";\nparent \"b\" \"a\";\n", quad("a"), quad("b"));
    shape_under_itself: format!("{}parent -s \"qShape\" \"qShape\";\n", quad("q"));
    instance_under_itself: format!("{}parent -s -add \"q\" \"q\";\n", quad("q"));
    joints_in_a_ring: "createNode joint -n \"a\";\ncreateNode joint -n \"b\" -p \"a\";\nparent \"a\" \"b\";\n";
    deep_hierarchy: deep("transform", 3_000);
    very_deep_hierarchy: deep("transform", 50_000);
    deep_joints: deep("joint", 3_000);
    doubling_instances: doubling(30);
    empty_node_name: format!("createNode transform -n \"\";\n{QUAD}");
    names_with_odd_characters: format!("{}{}{}", quad("1/2"), quad("a b"), quad("日本"));
    path_as_node_name: quad("|x|y|z");
    many_names_that_become_equal: many_names(20_000);
    mesh_that_is_a_transform: format!("createNode transform -n \"t\";\n{QUAD}");
    two_nodes_with_one_path: format!("{}{}", quad("q"), quad("q"));
    // Skin
    zero_weights: skinned("\tsetAttr -s 4 \".wl[0:3].w\" 1 0 0 1 0 0 1 0 0 1 0 0;\n");
    negative_weights: skinned("\tsetAttr -s 4 \".wl[0:3].w\" 2 0 2 1 -1 1 0 -5 1 0 1 1 0 1;\n");
    nan_weights: skinned("\tsetAttr -s 4 \".wl[0:3].w\" 1 0 nan 1 0 inf 1 0 1 1 0 1;\n");
    huge_weights: skinned("\tsetAttr -s 4 \".wl[0:3].w\" 2 0 1e308 1 1e308 1 0 1 1 0 1 1 0 1;\n");
    tiny_weights: skinned("\tsetAttr -s 4 \".wl[0:3].w\" 2 0 5e-324 1 5e-324 1 0 1 1 0 1 1 0 1;\n");
    huge_weight_count: skinned("\tsetAttr -s 4 \".wl[0:3].w\" 1e300 0 1;\n");
    weight_range_at_the_end: skinned("\tsetAttr \".wl[4294967290:4294967295].w\" 1 0 1;\n");
    all_weight_elements: skinned("\tsetAttr \".wl[0:4294967295].w\" 1 0 1 1 0 1 1 0 1 1 0 1;\n");
    influence_range_at_the_end: skinned("\tsetAttr \".wl[0].w[4294967295:4294967295]\" 1 1;\n");
    singular_bind_matrix: skinned(&format!("{WEIGHTS}\tsetAttr \".pm[0]\" -type \"matrix\" 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0;\n"));
    nan_bind_matrix: skinned(&format!("{WEIGHTS}\tsetAttr \".gm\" -type \"matrix\" nan 0 0 0 0 1 0 0 0 0 1 0 0 0 0 1;\n"));
    joint_scaled_to_zero: format!("{}setAttr \"a.s\" -type \"double3\" 0 0 0;\nconnectAttr \"a.s\" \"b.is\";\n", skinned(WEIGHTS));
    animated_joint_scaled_to_zero: format!("{}createNode animCurveTU -n \"c\";\n\tsetAttr -s 2 \".ktv[0:1]\" 1 1 5 0;\n\
        connectAttr \"c.o\" \"a.sx\";\n", skinned(WEIGHTS));
    skin_that_feeds_itself: format!("{}connectAttr \"skin.og[0]\" \"skin.ip[1].ig\";\n", skinned(WEIGHTS))
        .replace("connectAttr \"qShapeOrig.w\" \"skin.ip[0].ig\";\n", "");
    joint_that_is_its_own_influence_twice: format!("{}connectAttr \"a.wm\" \"skin.ma[1]\";\n", skinned(WEIGHTS));
    // Animation
    key_at_the_end_of_time: animated("\tsetAttr -s 2 \".ktv[0:1]\" 1 0 1e300 1;\n");
    nan_key_time: animated("\tsetAttr -s 3 \".ktv[0:2]\" 1 0 nan 5 10 1;\n");
    infinite_key_time: animated("\tsetAttr -s 2 \".ktv[0:1]\" 1 0 inf 1;\n");
    nan_key_value: animated("\tsetAttr -s 2 \".ktv[0:1]\" 1 nan 5 1;\n");
    keys_at_one_time: animated("\tsetAttr -s 3 \".ktv[0:2]\" 1 0 1 5 1 9;\n");
    nan_tangents: animated("\tsetAttr \".tan\" 1;\n\tsetAttr -s 2 \".ktv[0:1]\" 1 0 5 1;\n\
        \tsetAttr -s 2 \".kix[0:1]\" nan inf;\n\tsetAttr -s 2 \".kiy[0:1]\" nan 1;\n\
        \tsetAttr -s 2 \".kox[0:1]\" nan 0;\n\tsetAttr -s 2 \".koy[0:1]\" 1 nan;\n");
    // Textures and materials
    texture_name_with_a_line_break: textured("a\\nb.png");
    texture_name_with_at_signs: textured("a@@@b@.png");
    empty_texture_name: textured("");
    shading_ring: format!("{}createNode file -n \"f\";\ncreateNode lambert -n \"m\";\ncreateNode shadingEngine -n \"sg\";\n\
        connectAttr \"f.oc\" \"f.cg\";\nconnectAttr \"f.oc\" \"m.c\";\nconnectAttr \"m.oc\" \"m.ic\";\nconnectAttr \"m.oc\" \"sg.ss\";\n\
        connectAttr \"qShape.iog\" \"sg.dsm\" -na;\n", quad("q"));
    face_group_beyond_the_faces: grouped("f[5:4294967295]");
    all_faces_group: grouped("f[*]");
    odd_face_group: grouped("f[3:1]");
    // Settings
    zero_frame_rate: format!("{}currentUnit -t \"0fps\";\n", animated("\tsetAttr -s 2 \".ktv[0:1]\" 1 0 5 1;\n"));
    tiny_frame_rate: format!("{}currentUnit -t \"1e-300fps\";\n", animated("\tsetAttr -s 2 \".ktv[0:1]\" 1 0 5 1;\n"));
    huge_size_flag: quad_with("-s 4 \".vt", "-s 18446744073709551615 \".vt");
}

fn deep(node_type: &str, depth: usize) -> String {
    let mut s = String::new();
    for i in 0..depth {
        s += &format!("createNode {node_type} -n \"n{i}\"");
        if i > 0 {
            s += &format!(" -p \"n{}\"", i - 1);
        }
        s += ";\n";
    }
    s + &quad_shape("q", &format!("n{}", depth - 1))
}

/// Each level instances the next one twice: `2^levels` meshes.
fn doubling(levels: usize) -> String {
    let mut s = String::new();
    for i in 0..levels {
        for side in ["l", "r"] {
            s += &format!("createNode transform -n \"{side}{i}\"");
            if i > 0 {
                s += &format!(" -p \"l{}\"", i - 1);
            }
            s += ";\n";
            if i > 0 {
                s += &format!("parent -add \"{side}{i}\" \"r{}\";\n", i - 1);
            }
        }
    }
    s + &quad_shape("q", &format!("l{}", levels - 1))
}

fn many_names(count: usize) -> String {
    (0..count)
        .map(|i| {
            let name: String = [i / 400, i % 400]
                .iter()
                .map(|n| char::from_u32(0x4e00 + *n as u32).unwrap())
                .collect();
            quad(&name)
        })
        .collect()
}

fn textured(file: &str) -> String {
    format!(
        "{}createNode file -n \"f\";\n\tsetAttr \".ftn\" -type \"string\" \"{file}\";\n\
         createNode lambert -n \"m\";\ncreateNode shadingEngine -n \"sg\";\n\
         connectAttr \"f.oc\" \"m.c\";\nconnectAttr \"m.oc\" \"sg.ss\";\n\
         connectAttr \"qShape.iog\" \"sg.dsm\" -na;\n",
        quad("q")
    )
}

fn grouped(faces: &str) -> String {
    format!(
        "{}\tsetAttr \".iog[0].og[0].gcl\" -type \"componentList\" 1 \"{faces}\";\n\
         createNode lambert -n \"m\";\ncreateNode shadingEngine -n \"sg\";\n\
         connectAttr \"m.oc\" \"sg.ss\";\nconnectAttr \"qShape.iog.og[0]\" \"sg.dsm\" -na;\n",
        quad("q")
    )
}

#[test]
fn frame_ranges_that_cannot_be_baked_are_refused() {
    for range in ["0:1e15", "0:1000000", "9007199254740992:9007199254741002"] {
        let error = range.parse::<msc::FrameRange>().unwrap_err().to_string();
        assert!(error.contains("at most 1000000 frames"), "{error}");
    }
    assert!("1:1000000".parse::<msc::FrameRange>().is_ok());
}

#[test]
fn keys_far_apart_are_cut_with_a_warning() {
    let body = animated("\tsetAttr -s 2 \".ktv[0:1]\" -2000000000 0 2000000000 1;\n");
    let outcome = attack("keys_far_apart", &body);
    assert!(outcome.warned("too many to bake"), "{:?}", outcome.warnings);
}

// ---- Referenced files ----

fn reference(path: &str, namespace: &str) -> String {
    format!("file -r -ns \"{namespace}\" -dr 1 -rfn \"{namespace}RN\" \"{path}\";\n")
}

/// Converts `scene.ma` (`HEAD` and `body`) in a folder with the other `files`.
fn attack_files(name: &str, body: &str, files: &[(&str, String)]) -> Outcome {
    let dir = work_dir(name);
    for (file, text) in files {
        std::fs::write(dir.join(file), text).unwrap();
    }
    let scene = dir.join("scene.ma");
    std::fs::write(&scene, format!("{HEAD}{body}")).unwrap();
    survives(&scene, None)
}

#[test]
fn references_in_a_ring() {
    let a = format!("{HEAD}{}{}", reference("b.ma", "b"), quad("a"));
    let b = format!("{HEAD}{}{}", reference("a.ma", "a"), quad("b"));
    let files = [("a.ma", a), ("b.ma", b)];
    let outcome = attack_files("references_in_a_ring", &reference("a.ma", "x"), &files);
    assert_eq!(meshes(&outcome), 2);
}

/// Each file references the next one twice: 2^30 copies.
#[test]
fn references_that_double() {
    let files: Vec<(String, String)> = (0..30)
        .map(|i| {
            let next = format!("f{}.ma", i + 1);
            let body = format!("{}{}", reference(&next, "l"), reference(&next, "r"));
            (format!("f{i}.ma"), format!("{HEAD}{body}"))
        })
        .chain([("f30.ma".to_string(), format!("{HEAD}{}", quad("q")))])
        .collect();
    let files: Vec<(&str, String)> = files.iter().map(|(n, t)| (n.as_str(), t.clone())).collect();
    attack_files("references_that_double", &reference("f0.ma", "x"), &files);
}

#[test]
fn a_broken_reference_does_not_stop_the_scene() {
    let files = [("broken.ma", "createNode \"unterminated".to_string())];
    let body = format!("{}{}", reference("broken.ma", "b"), quad("q"));
    let outcome = attack_files("broken_reference", &body, &files);
    assert_eq!(meshes(&outcome), 1);
}

#[test]
fn reference_edits_that_lie_about_their_count() {
    let prop = [("prop.ma", format!("{HEAD}{}", quad("q")))];
    for (i, edits) in [
        "\"xRN\" \"xRN\" 4294967295 2 \"x:q\" \"translateX\" \" 5\"",
        "\"xRN\" \"xRN\" -1 2 \"x:q\" \"translateX\" \" 5\"",
        "\"xRN\" \"xRN\" 1 0 \"|x:q\" \"|x:q\" \"-s -r \"",
        "\"xRN\" \"xRN\" 1 2 \"x:q\" \"translateX\" \" 5; createNode transform\"",
        "\"xRN\"",
        "",
    ]
    .iter()
    .enumerate()
    {
        let body = format!(
            "{}createNode reference -n \"xRN\";\n\
             \tsetAttr \".ed\" -type \"dataReferenceEdits\" {edits};\n",
            reference("prop.ma", "x")
        );
        let outcome = attack_files(&format!("lying_edits_{i}"), &body, &prop);
        assert_eq!(meshes(&outcome), 1, "{edits}");
    }
}

// ---- One bad value must not spoil the rest ----

#[test]
fn a_bad_value_does_not_stop_the_scene() {
    for (i, bad) in [
        "setAttr \".t\" -type \"double3\" -1.#IND 0 0;",
        "setAttr \".t\" -type \"double3\" 1.#QNAN 0 0;",
        "setAttr \".t\" -type \"double3\" -nan(ind) 0 0;",
        "setAttr \".t\" -type \"double3\" 1.#INF 0 0;",
        "setAttr \".tx\" 1e999;",
    ]
    .iter()
    .enumerate()
    {
        let body = format!("createNode transform -n \"bad\";\n\t{bad}\n{}", quad("q"));
        let outcome = attack(&format!("bad_value_{i}"), &body);
        assert_eq!(meshes(&outcome), 1, "{bad}");
        assert!(!outcome.warnings.is_empty(), "{bad}: no warning");
    }
}

/// Commands that cannot be read at all stop the scene, with the line to look at.
#[test]
fn a_malformed_command_is_an_error_with_its_line() {
    for (i, bad) in [
        "setAttr \".x\" -type \"doubleArray\" 5 1 2;",
        "setAttr \".x\" -type \"string\";",
        "setAttr -s -1 \".x\";",
        "createNode;",
        "connectAttr \"a.b\";",
    ]
    .iter()
    .enumerate()
    {
        let body = format!("createNode transform -n \"bad\";\n\t{bad}\n{}", quad("q"));
        let error = attack(&format!("malformed_{i}"), &body).result.unwrap_err();
        assert!(error.contains("line 8: "), "{bad}: {error}");
    }
}

/// Edges that name a vertex that cannot exist must be reported, not moved to
/// vertex 0.
#[test]
fn impossible_edges_are_reported() {
    let body = quad_with(" 0 1 0 1 2 0", " -1 1 0 1 2 0").replace("3 0 0;", "3 -1 0;");
    let outcome = attack("impossible_edges", &body);
    assert_eq!(meshes(&outcome), 0);
    assert!(outcome.warned("q"), "{:?}", outcome.warnings);
}

// ---- The same scene written in another way gives the same result ----

fn converted(name: &str, body: &str) -> String {
    let outcome = attack(name, body);
    outcome.result.unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn assert_same(name: &str, body: &str, other: &str) {
    assert_ne!(body, other, "{name}: nothing changed");
    let expected = converted(&format!("{name}_a"), body);
    let actual = converted(&format!("{name}_b"), other);
    assert!(expected == actual, "{name}:\n{expected}\n!=\n{actual}");
}

#[test]
fn fixtures_do_not_depend_on_line_endings_or_comments() {
    for scene in common::find_scenes(&common::fixtures_dir()).unwrap() {
        let name = scene.file_stem().unwrap().to_string_lossy().into_owned();
        let text = std::fs::read_to_string(&scene).unwrap();
        let dir = work_dir(&format!("rewritten_{name}"));
        // Referenced files and textures are found by name.
        for other in common::find_scenes(&common::fixtures_dir()).unwrap() {
            std::fs::copy(&other, dir.join(other.file_name().unwrap())).unwrap();
        }
        let input = dir.join(scene.file_name().unwrap());
        let mut results = Vec::new();
        let commented = text.replace(";\n", "; // c \"\n/* ; */\n");
        for version in [text.clone(), text.replace('\n', "\r\n"), commented] {
            std::fs::write(&input, version).unwrap();
            results.push(survives(&input, None).result.unwrap());
        }
        assert!(results[0] == results[1], "{name}: CRLF changes the result");
        assert!(results[0] == results[2], "{name}: comments change it");
    }
}

#[test]
fn split_and_shuffled_ranges_are_the_same() {
    let whole = quad("q");
    let split = whole.replace(
        "\tsetAttr -s 4 \".vt[0:3]\" 0 0 0 1 0 0 1 0 -1 0 0 -1;\n",
        "\tsetAttr -s 4 \".vt\";\n\tsetAttr \".vt[2:3]\" 1 0 -1 0 0 -1;\n\
         \tsetAttr \".vt[0]\" 0 0 0;\n\tsetAttr \".vt[1]\" -type \"float3\" 1 0 0;\n",
    );
    assert_same("split_vertices", &whole, &split);
}

/// Faces are placed by their index, like every other multi attribute.
#[test]
fn faces_go_by_their_index() {
    let cube = std::fs::read_to_string(common::fixture("cube.ma")).unwrap();
    let start = cube.find("createNode mesh").unwrap();
    assert!(cube[start..].contains(".fc["));
    let two = |faces: &str| {
        quad("q")
            .replace(
                "\tsetAttr -ch 4 \".fc[0]\" -type \"polyFaces\" f 4 0 1 2 3;\n",
                faces,
            )
            .replace("-s 4 \".ed[0:3]\"", "-s 5 \".ed[0:4]\"")
            .replace("3 0 0;", "3 0 0 0 2 0;")
    };
    assert_same(
        "face_order",
        &two(
            "\tsetAttr -s 2 \".fc[0]\" -type \"polyFaces\" f 3 0 1 -5;\n\
              \tsetAttr \".fc[1]\" -type \"polyFaces\" f 3 4 2 3;\n",
        ),
        &two("\tsetAttr -s 2 \".fc[1]\" -type \"polyFaces\" f 3 4 2 3;\n\
              \tsetAttr \".fc[0]\" -type \"polyFaces\" f 3 0 1 -5;\n"),
    );
}

/// A value that is set twice counts once, with its last value.
#[test]
fn a_face_set_twice_is_one_face() {
    let once = quad("q");
    let face = "\tsetAttr -ch 4 \".fc[0]\" -type \"polyFaces\" f 4 0 1 2 3;\n";
    assert_same("face_twice", &once, &format!("{once}{face}"));
}

#[test]
fn long_attribute_names_are_the_same() {
    let extra = "\tsetAttr \".v\" no;\n\tsetAttr \".ds\" no;\n\
                 setAttr \"q.t\" -type \"double3\" 1 2 3;\nsetAttr \"q.rp\" -type \"double3\" 1 0 0;\n\
                 setAttr \"q.shxy\" 1;\nsetAttr \"q.rx\" 30;\nsetAttr \"q.rpt\" -type \"double3\" 0 1 0;\n";
    let long = extra
        .replace("\".v\"", "\".visibility\"")
        .replace("\".ds\"", "\".doubleSided\"")
        .replace("q.t\"", "q.translate\"")
        .replace("q.rp\"", "q.rotatePivot\"")
        .replace("q.shxy", "q.shearXY")
        .replace("q.rx", "q.rotateX")
        .replace("q.rpt\"", "q.rotatePivotTranslate\"");
    let q = quad("q");
    assert_same("long_names", &format!("{q}{extra}"), &format!("{q}{long}"));
}

#[test]
fn the_result_is_the_same_every_time() {
    for name in ["two_joints_anim.ma", "shaders.ma", "cube_two_materials.ma"] {
        let dir = work_dir(&format!("again_{name}"));
        let input = dir.join(name);
        std::fs::copy(common::fixture(name), &input).unwrap();
        let runs: Vec<Outcome> = (0..5).map(|_| survives(&input, None)).collect();
        for run in &runs[1..] {
            assert_eq!(run.result, runs[0].result, "{name}");
            assert_eq!(run.warnings, runs[0].warnings, "{name}");
        }
    }
}

// ---- Command line and files ----

/// Runs msc in `dir` and returns its exit code and stderr.
fn msc(dir: &std::path::Path, args: &[&str]) -> (Option<i32>, String) {
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_msc"))
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    (
        out.status.code(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

fn folder_with_cube(name: &str) -> std::path::PathBuf {
    let dir = work_dir(name);
    std::fs::copy(common::fixture("cube.ma"), dir.join("cube.ma")).unwrap();
    dir
}

#[test]
fn output_does_not_replace_files_that_are_not_usd() {
    let dir = folder_with_cube("precious_files");
    for name in ["other.ma", "other.mb", "photo.png", "notes.txt"] {
        std::fs::write(dir.join(name), "precious").unwrap();
        let (code, stderr) = msc(&dir, &["cube.ma", "-o", name]);
        let kept = std::fs::read_to_string(dir.join(name)).unwrap() == "precious";
        assert!(kept, "{name} was overwritten");
        assert_eq!(code, Some(1), "{name}: {stderr}");
    }
}

#[test]
fn copied_textures_do_not_replace_other_files() {
    let dir = work_dir("precious_texture");
    let text = std::fs::read_to_string(common::fixture("textured_cube.ma")).unwrap();
    std::fs::write(dir.join("s.ma"), text.replace("textures/", "images/")).unwrap();
    std::fs::create_dir_all(dir.join("images")).unwrap();
    std::fs::create_dir_all(dir.join("textures")).unwrap();
    let png = common::fixtures_dir().join("textures/checker.png");
    std::fs::copy(png, dir.join("images/checker.png")).unwrap();
    std::fs::write(dir.join("textures/checker.png"), "precious").unwrap();
    msc(&dir, &["s.ma", "--copy-textures"]);
    let kept = std::fs::read(dir.join("textures/checker.png")).unwrap();
    assert!(kept == b"precious", "textures/checker.png was overwritten");
}

#[test]
fn a_new_folder_as_output_is_made() {
    let dir = folder_with_cube("new_folder");
    for (args, file) in [
        (vec!["cube.ma", "-o", "new1/"], "new1/cube.usda"),
        (
            vec!["cube.ma", "--format", "usdz", "-o", "new2/"],
            "new2/cube.usdz",
        ),
    ] {
        let (code, stderr) = msc(&dir, &args);
        assert_eq!(code, Some(0), "{args:?}: {stderr}");
        assert!(dir.join(file).is_file(), "{args:?}");
    }
}

#[test]
fn an_error_says_its_cause_once() {
    let dir = folder_with_cube("one_cause");
    let (code, stderr) = msc(&dir, &["cube.ma", "-o", "cube.ma/x.usda"]);
    assert_eq!(code, Some(1));
    let cause = stderr.rsplit("(os error").next().unwrap();
    assert!(!cause.is_empty());
    assert_eq!(stderr.matches("(os error").count(), 1, "{stderr}");
}

/// A scene that fails leaves the output of an earlier run as it was.
#[test]
fn a_failed_conversion_keeps_the_old_output() {
    let dir = folder_with_cube("old_output");
    assert_eq!(msc(&dir, &["cube.ma"]).0, Some(0));
    let old = std::fs::read(dir.join("cube.usda")).unwrap();
    std::fs::write(dir.join("cube.ma"), "createNode transform").unwrap();
    assert_eq!(msc(&dir, &["cube.ma"]).0, Some(1));
    assert!(std::fs::read(dir.join("cube.usda")).unwrap() == old);
}

// ---- Binary scenes ----

fn attack_binary(name: &str, bytes: &[u8]) -> Outcome {
    let scene = work_dir(name).join("scene.mb");
    std::fs::write(&scene, bytes).unwrap();
    survives(&scene, None)
}

#[test]
fn binary_square() {
    let outcome = attack_binary("mb_square", &mesh_scene(&square(&[0, 1, 2, 3 | FACE_END])));
    assert_eq!(meshes(&outcome), 1, "{:?}", outcome.warnings);
}

#[test]
fn binary_skinned_square() {
    let outcome = attack_binary("mb_skinned", &skinned_scene());
    let layer = layer(&outcome);
    let mesh = layer.of_type("Mesh")[0];
    assert!(mesh.value("material:binding").is_some());
    let weights = mesh.numbers("primvars:skel:jointWeights");
    assert_eq!(weights, [1.0, 0.0, 0.75, 0.25, 0.5, 0.5, 0.75, 0.25]);
}

#[test]
fn binary_mesh_with_lying_counts() {
    for (i, data) in [
        words(&[0xffff_ffff]),
        words(&[0xffff_fffc, 0]),
        words(&[0, 0xffff_fffe]),
        words(&[0, 0, 0xffff_ffff]),
        words(&[0, 0, 0, 0, 0xffff_ffff]),
        square(&[0, 1, 2, 3]),
        square(&[0, 1, 2, 0x3fff_ffff | FACE_END]),
        square(&[0xffff_ffff; 4]),
    ]
    .iter()
    .enumerate()
    {
        attack_binary(&format!("mb_lying_counts_{i}"), &mesh_scene(data));
    }
}

#[test]
fn binary_relationship_with_a_huge_count() {
    let mut data = b"link\0node\0".to_vec();
    data.extend(words(&[0xffff_ffff]));
    let bytes = group(
        b"Maya",
        &[group(b"CONS", &[group(b"CONN", &[chunk(b"RELA", &data)])])],
    );
    attack_binary("mb_huge_relationship", &bytes);
}

#[test]
fn binary_scene_cut_anywhere() {
    let whole = mesh_scene(&square(&[0, 1, 2, 3 | FACE_END]));
    for end in (0..whole.len()).step_by(13) {
        attack_binary("mb_cut", &whole[..end]);
    }
}

#[test]
fn binary_groups_nested_very_deep() {
    let mut inner = group(b"XFRM", &[]);
    for _ in 0..5_000 {
        inner = group(b"XFRM", &[inner]);
    }
    attack_binary("mb_deep", &group(b"Maya", &[inner]));
}

// ---- Results that must agree with each other ----

/// Names in namespaces, and names that differ only after they are made valid.
#[test]
fn names_that_become_equal_stay_apart() {
    let body = format!("{}{}{}", quad("a:b"), quad("a_b"), quad("a_b_1"));
    let outcome = attack("equal_names", &body);
    let layer = layer(&outcome);
    let names: Vec<&str> = layer.prims.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["a_b", "a_b_1", "a_b_1_1"]);
}

/// A child of a skeleton, a root and a material with the names msc itself uses.
#[test]
fn names_that_msc_uses_itself() {
    let skin = skinned(WEIGHTS)
        .replace("\"q\"", "\"Looks\"")
        .replace(
            "createNode joint -n \"a\"",
            "createNode joint -n \"SkelRoot\"",
        )
        .replace("-p \"a\"", "-p \"SkelRoot\"")
        .replace("\"a.wm\"", "\"SkelRoot.wm\"");
    let body = format!(
        "{skin}createNode transform -n \"Animation\" -p \"SkelRoot\";\n{}\
         createNode lambert -n \"PreviewSurface\";\ncreateNode shadingEngine -n \"sg\";\n\
         connectAttr \"PreviewSurface.oc\" \"sg.ss\";\nconnectAttr \"qShape.iog\" \"sg.dsm\" -na;\n\
         createNode animCurveTA -n \"c\";\n\tsetAttr -s 2 \".ktv[0:1]\" 1 0 5 90;\n\
         connectAttr \"c.o\" \"SkelRoot.rz\";\n",
        quad_shape("w", "Animation")
    );
    let outcome = attack("own_names", &body);
    let layer = layer(&outcome);
    assert_eq!(layer.of_type("Mesh").len(), 2);
    assert_eq!(layer.of_type("SkelAnimation").len(), 1);
}

/// The world matrix of the mesh `name`: the product of the matrices above it.
fn world(prims: &[usda::Prim], name: &str) -> Option<[[f64; 4]; 4]> {
    let identity = std::array::from_fn(|i| std::array::from_fn(|j| f64::from(i == j)));
    for prim in prims {
        let local = prim.value("xformOp:transform").map_or(identity, |m| {
            std::array::from_fn(|i| {
                std::array::from_fn(|j| m.items()[i].items()[j].number().unwrap())
            })
        });
        if prim.name == name {
            return Some(local);
        }
        if let Some(below) = world(&prim.children, name) {
            // Row vectors: the child's matrix comes first.
            return Some(std::array::from_fn(|i| {
                std::array::from_fn(|j| (0..4).map(|k| below[i][k] * local[k][j]).sum())
            }));
        }
    }
    None
}

/// A mesh below a joint stays where Maya shows it, also when a joint above it
/// has a scale of 0 in one axis.
#[test]
fn meshes_below_joints_stay_in_place() {
    for (i, scale) in ["1 1 1", "2 3 4", "1 0 1", "0 0 0"].iter().enumerate() {
        let body = format!(
            "createNode transform -n \"g\";\n\tsetAttr \".t\" -type \"double3\" 5 0 0;\n\
             createNode joint -n \"a\" -p \"g\";\n\tsetAttr \".s\" -type \"double3\" {scale};\n\
             createNode transform -n \"held\" -p \"a\";\n\
             \tsetAttr \".t\" -type \"double3\" 1 10 100;\n{}",
            quad_shape("held", "held")
        );
        let outcome = attack(&format!("below_joints_{i}"), &body);
        let s: Vec<f64> = scale.split(' ').map(|v| v.parse().unwrap()).collect();
        let m = world(&layer(&outcome).prims, "held").unwrap();
        let expected = [5.0 + s[0], 10.0 * s[1], 100.0 * s[2]];
        for (a, b) in m[3].iter().zip(expected) {
            assert!(
                (a - b).abs() < 1e-9,
                "scale {scale}: {:?} != {expected:?}",
                m[3]
            );
        }
    }
}

/// Text and binary scenes with the same content give the same file.
#[test]
fn text_and_binary_give_the_same() {
    let binary = attack_binary("same_mb", &skinned_scene()).result.unwrap();
    let text = "createNode transform -n \"q\";\n\tsetAttr \".t\" -type \"double3\" 1 2 3;\n\
        createNode mesh -n \"qShape\" -p \"q\";\n\
        createNode mesh -n \"qShapeOrig\" -p \"q\";\n\tsetAttr \".io\" yes;\n"
        .to_string()
        + QUAD
        + "createNode joint -n \"a\";\ncreateNode joint -n \"b\" -p \"a\";\n\
        \tsetAttr \".t\" -type \"double3\" 0 2 0;\ncreateNode skinCluster -n \"skin\";\n\
        \tsetAttr -s 4 \".wl[0:3].w\" 2 0 0 1 1 2 0 0.25 1 0.75 2 0 0.5 1 0.5 2 0 0.75 1 0.25;\n\
        \tsetAttr \".pm[0]\" -type \"matrix\" 1 0 0 0 0 1 0 0 0 0 1 0 0 0 0 1;\n\
        createNode lambert -n \"red\";\n\tsetAttr \".c\" -type \"float3\" 1 0 0;\n\
        createNode shadingEngine -n \"redSG\";\n\
        connectAttr \"a.wm\" \"skin.ma[0]\";\nconnectAttr \"b.wm\" \"skin.ma[1]\";\n\
        connectAttr \"qShapeOrig.w\" \"skin.ip[0].ig\";\nconnectAttr \"skin.og[0]\" \"qShape.i\";\n\
        connectAttr \"red.oc\" \"redSG.ss\";\nconnectAttr \"qShape.iog\" \"redSG.dsm\" -na;\n";
    let text = attack("same_ma", &text).result.unwrap();
    // The binary scene sets no units.
    let body = |s: &str| s[s.find("def ").unwrap()..].to_string();
    assert!(body(&binary) == body(&text), "{binary}\n!=\n{text}");
}

/// Faces assigned to materials by index, when some indices are missing.
#[test]
fn face_groups_follow_the_face_index() {
    let two = grouped("f[7]")
        .replace("-s 4 \".ed[0:3]\"", "-s 5 \".ed[0:4]\"")
        .replace("3 0 0;", "3 0 0 0 2 0;")
        .replace(
            "\".fc[0]\" -type \"polyFaces\" f 4 0 1 2 3;",
            "\".fc[2]\" -type \"polyFaces\" f 3 0 1 -5;\n\tsetAttr \".fc[7]\" f 3 4 2 3;",
        );
    let outcome = attack("face_index_groups", &two);
    let layer = layer(&outcome);
    let subset = layer.of_type("GeomSubset")[0];
    assert_eq!(subset.numbers("indices"), [1.0]);
}

/// Moving a node to another parent and back changes nothing.
#[test]
fn parenting_there_and_back() {
    let scene = format!("createNode transform -n \"g\";\n{}", quad("q"));
    let moved = format!("{scene}parent \"q\" \"g\";\nparent -w \"g|q\";\n");
    assert_same("there_and_back", &scene, &moved);
    let instanced = format!("{scene}parent -add \"q\" \"g\";\nparent \"q\" \"g\";\n");
    assert_same(
        "instance_becomes_parent",
        &format!("{scene}parent \"q\" \"g\";\n"),
        &instanced,
    );
}

/// The units of the scene do not depend on where `currentUnit` is written or
/// on the long or short names.
#[test]
fn unit_names_are_the_same() {
    let unit = |text: &str| format!("currentUnit {text};\n{}", quad("q"));
    assert_same(
        "unit_names",
        &unit("-l meter -a radian -t ntsc"),
        &unit("-linear m -angle rad -time 30fps"),
    );
}

/// `segmentScaleCompensate` undoes the parent joint's scale at every frame,
/// also when only the parent is animated.
#[test]
fn animated_parent_scale_is_compensated() {
    let body = format!(
        "{}connectAttr \"a.s\" \"b.is\";\ncreateNode animCurveTU -n \"c\";\n\
         \tsetAttr \".tan\" 2;\n\tsetAttr -s 2 \".ktv[0:1]\" 1 1 3 4;\nconnectAttr \"c.o\" \"a.sy\";\n",
        skinned(WEIGHTS)
    );
    let outcome = attack("animated_parent_scale", &body);
    let layer = layer(&outcome);
    let animation = layer.of_type("SkelAnimation")[0];
    let scales = &animation
        .properties
        .iter()
        .find(|p| p.name == "scales.timeSamples")
        .unwrap()
        .samples;
    let y =
        |frame: usize, joint: usize| scales[frame].1.items()[joint].items()[1].number().unwrap();
    assert_eq!([y(0, 0), y(2, 0)], [1.0, 4.0]);
    assert_eq!([y(0, 1), y(2, 1)], [1.0, 0.25]);
}
