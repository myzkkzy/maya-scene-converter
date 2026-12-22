//! Referenced scenes (#26, ADR 0024).

mod common;

use std::path::{Path, PathBuf};

use msc::ConvertOptions;

const HEAD: &str = "//Maya ASCII 2026 scene\n//Codeset: 65001\n";
const UNITS: &str = "requires maya \"2026\";\n\
     currentUnit -l centimeter -a degree -t film;\n";
const TOP: &str = "createNode transform -s -n \"top\";\n\
     \tsetAttr \".t\" -type \"double3\" 0 1000.1 0 ;\n";

fn work_dir(name: &str) -> PathBuf {
    let dir = common::out_dir().join("references").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Converts `input` and returns the USD text and the warnings, without the
/// name of the input.
fn convert(input: &Path, dir: &Path) -> (String, Vec<String>) {
    let output = dir.join("out.usda");
    let options = ConvertOptions {
        output: Some(output.clone()),
        ..ConvertOptions::default()
    };
    let report = msc::convert(input, &options).unwrap();
    let input = format!("{}: ", input.display());
    let warnings = report
        .warnings
        .iter()
        .map(|w| w.strip_prefix(&input).unwrap().to_string())
        .collect();
    (std::fs::read_to_string(output).unwrap(), warnings)
}

/// Writes `scene.ma` with `references` before `body`, and converts it.
fn convert_scene(dir: &Path, references: &str, body: &str) -> (String, Vec<String>) {
    let scene = dir.join("scene.ma");
    std::fs::write(&scene, format!("{HEAD}{references}{UNITS}{TOP}{body}")).unwrap();
    convert(&scene, dir)
}

/// The lines from the prim `name` to its closing brace.
fn prim<'a>(text: &'a str, name: &str) -> &'a str {
    let start = text
        .find(&format!("\"{name}\"\n"))
        .unwrap_or_else(|| panic!("no prim {name}:\n{text}"));
    let line = text[..start].rfind('\n').unwrap() + 1;
    let indent = text[line..].len() - text[line..].trim_start().len();
    let end = format!("\n{}}}\n", " ".repeat(indent));
    let len = text[line..].find(&end).unwrap() + end.len();
    &text[line..line + len]
}

#[test]
fn referenced_meshes_are_written_with_their_edits() {
    let dir = work_dir("fixture");
    let (text, warnings) = convert(&common::fixture("reference_scene.ma"), &dir);
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(text.matches("def Mesh \"").count(), 2, "{text}");

    // "a": moved by a setAttr edit, with the referenced file's material.
    let a = prim(&text, "a_prop");
    assert!(a.contains("(2, 0, 0, 1)"), "{a}");
    assert!(a.contains("(0, 1, 0, 1)"), "{a}");
    assert!(a.contains("a_propMat>"), "{a}");

    // "b": below the scene's group, animated and shaded by the scene.
    let b = prim(prim(&text, "set"), "b_prop");
    assert!(b.contains("(0, 0, 0, 1)"), "{b}");
    assert!(
        b.contains("1: ( (1, 0, 0, 0), (0, 1, 0, 0), (0, 0, 1, 0), (0, 1, 0, 1) )"),
        "{b}"
    );
    assert!(
        b.contains("11: ( (1, 0, 0, 0), (0, 1, 0, 0), (0, 0, 1, 0), (0, 3, 0, 1) )"),
        "{b}"
    );
    assert!(b.contains("blueMat>") && !b.contains("propMat"), "{b}");
}

#[test]
fn references_of_references_are_read_from_their_own_folder() {
    let dir = work_dir("nested");
    std::fs::create_dir_all(dir.join("parts/deep/tex")).unwrap();
    let prop = std::fs::read_to_string(common::fixture("reference_prop.ma")).unwrap();
    // The material gets a texture next to the innermost file.
    let prop = prop
        .replace(
            "createNode shadingEngine",
            "createNode file -n \"tex\";\n\tsetAttr \".ftn\" -type \"string\" \"tex/red.png\";\ncreateNode shadingEngine",
        )
        .replace("// End", "connectAttr \"tex.oc\" \"propMat.c\";\n// End");
    std::fs::write(dir.join("parts/deep/prop.ma"), prop).unwrap();
    std::fs::write(dir.join("parts/deep/tex/red.png"), "png").unwrap();
    // The middle file edits the inner one; the scene edits both.
    std::fs::write(
        dir.join("parts/middle.ma"),
        format!(
            "{HEAD}file -r -ns \"in\" -dr 1 -rfn \"inRN\" \"deep/prop.ma\";\n{UNITS}\
             createNode transform -n \"holder\";\n\
             createNode reference -n \"inRN\";\n\
             \tsetAttr \".ed\" -type \"dataReferenceEdits\" \"inRN\" \"inRN\" 2\n\
             \t\t0 \"|in:prop\" \"|holder\" \"-s -r \"\n\
             \t\t2 \"|holder|in:prop\" \"translate\" \" -type \\\"double3\\\" 7 0 0\";\n"
        ),
    )
    .unwrap();
    let (text, warnings) = convert_scene(
        &dir,
        "file -rdi 1 -ns \"mid\" -rfn \"midRN\" \"parts/middle.ma\";\n\
         file -rdi 2 -ns \"in\" -rfn \"mid:inRN\" \"parts/deep/prop.ma\";\n\
         file -r -ns \"mid\" -dr 1 -rfn \"midRN\" \"parts/middle.ma\";\n",
        "createNode reference -n \"midRN\";\n\
         \tsetAttr \".ed\" -type \"dataReferenceEdits\" \"midRN\" \"midRN\" 0 \"mid:inRN\" 1\n\
         \t\t2 \"|mid:holder|mid:in:prop|mid:in:tile\" \"translate\" \" -type \\\"double3\\\" 0 9 0\"\n\
         \t\t\"midRN\" 1\n\
         \t\t2 \"|mid:holder\" \"translate\" \" -type \\\"double3\\\" 0 0 8\";\n",
    );
    assert!(warnings.is_empty(), "{warnings:?}");
    let holder = prim(&text, "mid_holder");
    assert!(holder.contains("(0, 0, 8, 1)"), "{holder}");
    assert!(
        prim(holder, "mid_in_prop").contains("(7, 0, 0, 1)"),
        "{holder}"
    );
    assert!(
        prim(holder, "mid_in_tile").contains("(0, 9, 0, 1)"),
        "{holder}"
    );
    assert!(text.contains("@./parts/deep/tex/red.png@"), "{text}");
}

#[test]
fn references_that_cannot_be_read_are_warnings() {
    let dir = work_dir("unreadable");
    std::fs::copy(common::fixture("reference_prop.ma"), dir.join("prop.ma")).unwrap();
    std::fs::write(dir.join("model.fbx"), "").unwrap();
    std::fs::write(
        dir.join("broken.ma"),
        "//Maya ASCII 2026 scene\ncreateNode mesh",
    )
    .unwrap();
    std::fs::write(
        dir.join("loop.ma"),
        format!("{HEAD}file -r -ns \"x\" -rfn \"xRN\" \"loop.ma\";\n{UNITS}"),
    )
    .unwrap();
    let (text, warnings) = convert_scene(
        &dir,
        "file -rdi 1 -ns \"off\" -dr 1 -rfn \"offRN\" \"prop.ma\";\n\
         file -r -ns \"gone\" -rfn \"goneRN\" \"C:/nowhere/gone_26.ma\";\n\
         file -r -ns \"off\" -dr 1 -rfn \"offRN\" \"prop.ma\";\n\
         file -r -ns \"fbx\" -rfn \"fbxRN\" \"model.fbx\";\n\
         file -r -ns \"bad\" -rfn \"badRN\" \"broken.ma\";\n\
         file -r -ns \"loop\" -rfn \"loopRN\" \"loop.ma\";\n\
         file -r -ns \"ok\" -rfn \"okRN\" \"prop.ma\";\n",
        // Edits and connections of a missing reference are not reported again.
        "createNode transform -n \"t\";\n\
         createNode reference -n \"goneRN\";\n\
         \tsetAttr \".ed\" -type \"dataReferenceEdits\" \"goneRN\" \"goneRN\" 1\n\
         \t\t5 3 \"goneRN\" \"|gone:a.translate\" \"goneRN.placeHolderList[1]\" \"\";\n\
         connectAttr \"goneRN.phl[1]\" \"t.t\";\n",
    );
    let expected = [
        "line 4: reference C:/nowhere/gone_26.ma not found; the reference is not expanded",
        "line 5: reference offRN (prop.ma) is unloaded in the scene; the reference is not expanded",
        "line 6: reference model.fbx: only .ma and .mb files can be read; the reference is not expanded",
        "line 7: reference broken.ma: ",
        "loop.ma: line 3: reference loop.ma contains itself; the reference is not expanded",
    ];
    assert_eq!(warnings.len(), expected.len(), "{warnings:#?}");
    for (w, e) in warnings.iter().zip(expected) {
        assert!(w.starts_with(e), "{w}\nexpected {e}");
    }
    // The reference that can be read is written.
    assert_eq!(text.matches("def Mesh \"").count(), 1, "{text}");
    prim(&text, "ok_prop");
}

#[test]
fn problems_inside_references_are_reported() {
    let dir = work_dir("problems");
    let prop = std::fs::read_to_string(common::fixture("reference_prop.ma")).unwrap();
    std::fs::write(
        dir.join("prop.ma"),
        prop.replace("-l centimeter", "-l meter")
            .replace("// End", "connectAttr \"nope.t\" \"prop.t\";\n// End"),
    )
    .unwrap();
    let (text, warnings) = convert_scene(
        &dir,
        "file -r -ns \"p\" -rfn \"pRN\" \"prop.ma\";\n",
        "createNode reference -n \"pRN\";\n\
         \tsetAttr \".ed\" -type \"dataReferenceEdits\" \"pRN\" \"pRN\" 3\n\
         \t\t2 \"|p:old\" \"visibility\" \" 0\"\n\
         \t\t2 \"|p:prop\" \"visibility\" \" 0\"\n\
         \t\t3 \"p:old.o\" \"|p:prop.v\" \"\";\n",
    );
    assert_eq!(warnings.len(), 3, "{warnings:#?}");
    assert!(warnings[0].starts_with("prop.ma: line 3"), "{warnings:#?}");
    assert!(
        warnings[0].ends_with("no node named \"nope\""),
        "{warnings:#?}"
    );
    assert!(
        warnings[1].ends_with(
            "2 of 3 reference edits cannot be applied (the first: no node named \"|p:old\")"
        ),
        "{warnings:#?}"
    );
    assert!(
        warnings[2].contains("its length unit differs"),
        "{warnings:#?}"
    );
    // The scene's unit counts, and the good edit is applied.
    assert!(text.contains("metersPerUnit = 0.01\n"), "{text}");
    assert!(prim(&text, "p_prop").contains("\"invisible\""), "{text}");
}

/// A rig that skins a referenced mesh, laid out as Maya writes it: the
/// deformed shape is made in the scene and moved under the referenced
/// transform, and the referenced shape becomes its intermediate input.
#[test]
fn referenced_meshes_can_be_deformed_by_the_scene() {
    let dir = work_dir("deformed");
    std::fs::copy(common::fixture("reference_prop.ma"), dir.join("prop.ma")).unwrap();
    let (text, warnings) = convert_scene(
        &dir,
        "file -r -ns \"p\" -dr 1 -rfn \"pRN\" \"prop.ma\";\n",
        r#"createNode joint -n "bone";
createNode fosterParent -n "pRNfosterParent1";
createNode mesh -n "tileShapeDeformed" -p "pRNfosterParent1";
	setAttr -k off ".v";
	setAttr ".vir" yes;
createNode reference -n "pRN";
	setAttr ".ed" -type "dataReferenceEdits"
		"pRN"
		"pRN" 0
		"pRN" 5
		0 "|pRNfosterParent1|tileShapeDeformed" "|p:prop|p:tile" "-s -r "
		2 "|p:prop|p:tile|p:tileShape" "intermediateObject" " 1"
		3 "|p:prop|p:tile|p:tileShape.instObjGroups" "p:propSG.dagSetMembers" "-na"
		5 3 "pRN" "|p:prop|p:tile|p:tileShape.worldMesh" "pRN.placeHolderList[1]" ""
		5 4 "pRN" "p:propSG.dagSetMembers" "pRN.placeHolderList[2]" "";
createNode skinCluster -n "skin";
	setAttr -s 4 ".wl";
	setAttr ".wl[0:3].w"  1 0 1 1 0 1 1 0 1 1 0 1;
	setAttr ".pm[0]" -type "matrix" 1 0 0 0 0 1 0 0 0 0 1 0 0 0 0 1;
	setAttr ".gm" -type "matrix" 1 0 0 0 0 1 0 0 0 0 1 0 0 1 0 1;
connectAttr "pRNfosterParent1.msg" "pRN.fp";
connectAttr "bone.wm" "skin.ma[0]";
connectAttr "pRN.phl[1]" "skin.ip[0].ig";
connectAttr "skin.og[0]" "tileShapeDeformed.i";
connectAttr "tileShapeDeformed.iog" "pRN.phl[2]";
"#,
    );
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(text.matches("def Mesh \"").count(), 1, "{text}");
    let mesh = prim(&text, "p_tile");
    assert!(mesh.contains("def Mesh \"tileShapeDeformed\""), "{mesh}");
    assert!(
        mesh.contains("point3f[] points = [(0, 0, 0), (1, 0, 0)"),
        "{mesh}"
    );
    assert!(mesh.contains("jointWeights = [1, 1, 1, 1]"), "{mesh}");
    assert!(mesh.contains("p_propMat>"), "{mesh}");
}

/// Edits use long names, files short ones: the edit still replaces the value.
#[test]
fn edits_replace_values_written_with_short_names() {
    let dir = work_dir("long_names");
    let prop = std::fs::read_to_string(common::fixture("reference_prop.ma")).unwrap();
    let pivot = "createNode transform -n \"prop\";\n\tsetAttr \".rp\" -type \"double3\" 1 0 0 ;\n\
                 \tsetAttr \".r\" -type \"double3\" 0 0 90 ;\n";
    let prop = prop.replace("createNode transform -n \"prop\";\n", pivot);
    std::fs::write(dir.join("prop.ma"), prop).unwrap();
    let (text, warnings) = convert_scene(
        &dir,
        "file -r -ns \"p\" -dr 1 -rfn \"pRN\" \"prop.ma\";\n",
        "createNode reference -n \"pRN\";\n\
         \tsetAttr \".ed\" -type \"dataReferenceEdits\" \"pRN\" \"pRN\" 3\n\
         \t\t2 \"p:propMat\" \"color\" \" -type \\\"float3\\\" 0 1 0\"\n\
         \t\t2 \"p:propMat\" \"colorB\" \" 0.5\"\n\
         \t\t2 \"|p:prop\" \"rotatePivotX\" \" 3\";\n",
    );
    assert!(warnings.is_empty(), "{warnings:?}");
    assert!(text.contains("diffuseColor = (0, 1, 0.5)"), "{text}");
    // Rotated by 90 degrees about (3, 0, 0): the origin goes to (3, -3, 0).
    assert!(prim(&text, "p_prop").contains("(3, -3, 0, 1)"), "{text}");
}
