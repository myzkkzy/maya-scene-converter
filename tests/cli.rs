//! Runs the built `msc` executable as a user would.

mod common;

use std::path::PathBuf;
use std::process::{Command, Output};

fn msc(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_msc"))
        .args(args)
        .output()
        .expect("failed to run msc")
}

fn stdout(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn stderr(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

#[test]
fn help_lists_every_documented_option() {
    let o = msc(&["--help"]);
    assert!(o.status.success());
    let help = stdout(&o);
    for opt in [
        "<INPUT>",
        "--output",
        "--format",
        "--recursive",
        "--frame-range",
        "--no-anim",
        "--no-skin",
        "--copy-textures",
        "--verbose",
        "--version",
    ] {
        assert!(help.contains(opt), "--help is missing {opt}:\n{help}");
    }
}

#[test]
fn version_prints_package_version() {
    let o = msc(&["--version"]);
    assert!(o.status.success());
    assert_eq!(
        stdout(&o).trim(),
        format!("msc {}", env!("CARGO_PKG_VERSION"))
    );
}

#[test]
fn missing_input_argument_is_a_usage_error() {
    let o = msc(&[]);
    assert_eq!(o.status.code(), Some(2));
    assert!(stderr(&o).contains("<INPUT>"));
}

#[test]
fn nonexistent_input_fails_with_exit_code_1() {
    let o = msc(&["does/not/exist.ma"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(stderr(&o).contains("input not found"), "{}", stderr(&o));
}

#[test]
fn unsupported_extension_fails_with_exit_code_1() {
    let o = msc(&["Cargo.toml"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(stderr(&o).contains("unsupported input"), "{}", stderr(&o));
}

#[test]
fn folder_input_is_not_implemented_yet() {
    // Folder input arrives with issue #25.
    let o = msc(&["src"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(stderr(&o).contains("not implemented"), "{}", stderr(&o));
}

/// A fresh folder under `out/cli/` for one test.
fn work_dir(name: &str) -> PathBuf {
    let dir = common::out_dir().join("cli").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn converts_the_cube_to_the_given_file() {
    let dir = work_dir("to_file");
    let output = dir.join("cube.usda");
    let cube = common::fixture("cube.ma");
    let o = msc(&[cube.to_str().unwrap(), "-o", output.to_str().unwrap()]);
    assert_eq!(o.status.code(), Some(0), "{}", stderr(&o));
    assert_eq!(stdout(&o).trim(), output.display().to_string());
    assert!(stderr(&o).is_empty(), "{}", stderr(&o));
    let text = std::fs::read_to_string(&output).unwrap();
    assert!(text.starts_with("#usda 1.0\n"), "{text}");
    for expected in [
        "metersPerUnit = 0.01",
        r#"upAxis = "Y""#,
        r#"def Xform "pCube1""#,
        r#"def Mesh "pCube1Shape""#,
    ] {
        assert!(text.contains(expected), "missing {expected}:\n{text}");
    }
}

#[test]
fn writes_next_to_the_input_by_default() {
    let dir = work_dir("next_to_input");
    let input = dir.join("Cube Scene.ma");
    std::fs::copy(common::fixture("cube.ma"), &input).unwrap();
    let o = msc(&[input.to_str().unwrap()]);
    assert_eq!(o.status.code(), Some(0), "{}", stderr(&o));
    assert!(dir.join("Cube Scene.usda").is_file());
}

#[test]
fn missing_output_folders_are_created() {
    let dir = work_dir("new_folders");
    let output = dir.join("a").join("b").join("cube.usda");
    let cube = common::fixture("cube.ma");
    let o = msc(&[cube.to_str().unwrap(), "-o", output.to_str().unwrap()]);
    assert_eq!(o.status.code(), Some(0), "{}", stderr(&o));
    assert!(output.is_file());
}

#[test]
fn output_folder_gets_the_input_name() {
    let dir = work_dir("to_folder");
    let cube = common::fixture("cube.ma");
    let o = msc(&[cube.to_str().unwrap(), "-o", dir.to_str().unwrap()]);
    assert_eq!(o.status.code(), Some(0), "{}", stderr(&o));
    assert!(dir.join("cube.usda").is_file());
}

#[test]
fn warnings_are_shown_and_still_succeed() {
    // A scene without the default `top` camera gets an up-axis warning.
    let dir = work_dir("warnings");
    let input = dir.join("no_camera.ma");
    std::fs::write(
        &input,
        "//Maya ASCII 2026 scene\nrequires maya \"2026\";\ncreateNode transform -n \"a\";\n",
    )
    .unwrap();
    let o = msc(&[input.to_str().unwrap()]);
    assert_eq!(o.status.code(), Some(0), "{}", stderr(&o));
    let err = stderr(&o);
    assert!(
        err.contains("WARN") && err.contains(r#"no default "top" camera"#),
        "{err}"
    );
    assert!(dir.join("no_camera.usda").is_file());
}

#[test]
fn verbose_logs_progress() {
    let dir = work_dir("verbose");
    let cube = common::fixture("cube.ma");
    let o = msc(&[cube.to_str().unwrap(), "-o", dir.to_str().unwrap(), "-v"]);
    assert_eq!(o.status.code(), Some(0), "{}", stderr(&o));
    let err = stderr(&o);
    assert!(err.contains("1 meshes") && err.contains("wrote"), "{err}");
}

#[test]
fn broken_mb_fails_with_the_file_and_offset() {
    let dir = work_dir("mb_broken");
    let input = dir.join("scene.mb");
    std::fs::write(&input, b"FOR4").unwrap();
    let o = msc(&[input.to_str().unwrap()]);
    assert_eq!(o.status.code(), Some(1));
    let err = stderr(&o);
    assert!(err.contains("scene.mb: offset 0x0: "), "{err}");
    assert!(!dir.join("scene.usda").exists());
}

#[test]
fn mb_input_is_converted() {
    let dir = work_dir("mb");
    let input = dir.join("scene.mb");
    // The smallest Maya binary scene: an empty `Maya` form.
    std::fs::write(&input, b"FOR4\0\0\0\x04Maya").unwrap();
    let o = msc(&[input.to_str().unwrap()]);
    assert_eq!(o.status.code(), Some(0), "{}", stderr(&o));
    assert!(stderr(&o).contains("no HEAD form"), "{}", stderr(&o));
    let text = std::fs::read_to_string(dir.join("scene.usda")).unwrap();
    assert!(text.starts_with("#usda 1.0\n"), "{text}");
}

#[test]
fn usdz_is_written_next_to_the_other_outputs() {
    let dir = work_dir("usdz");
    let cube = common::fixture("cube.ma");
    let o = msc(&[
        cube.to_str().unwrap(),
        "-o",
        dir.to_str().unwrap(),
        "--format",
        "usdz",
    ]);
    assert_eq!(o.status.code(), Some(0), "{}", stderr(&o));
    assert!(dir.join("cube.usdz").is_file());
}

#[test]
fn output_extension_must_match_the_format() {
    let dir = work_dir("extension");
    let cube = common::fixture("cube.ma");
    for (name, format) in [("a.usda", "usdz"), ("a.usdz", "usda")] {
        let output = dir.join(name);
        let o = msc(&[
            cube.to_str().unwrap(),
            "-o",
            output.to_str().unwrap(),
            "--format",
            format,
        ]);
        assert_eq!(o.status.code(), Some(1));
        let err = stderr(&o);
        assert!(err.contains(&format!("with --format {format}")), "{err}");
        assert!(!output.exists());
    }
}

#[test]
fn refuses_to_overwrite_the_input() {
    let dir = work_dir("overwrite");
    let input = dir.join("a.ma");
    std::fs::copy(common::fixture("cube.ma"), &input).unwrap();
    let o = msc(&[input.to_str().unwrap(), "-o", input.to_str().unwrap()]);
    assert_eq!(o.status.code(), Some(1));
    assert!(stderr(&o).contains("overwrite the input"), "{}", stderr(&o));
    assert!(
        std::fs::read_to_string(&input)
            .unwrap()
            .starts_with("//Maya ASCII")
    );
}

#[test]
fn parse_errors_fail_with_the_file_and_line() {
    let dir = work_dir("parse_error");
    let input = dir.join("broken.ma");
    std::fs::write(
        &input,
        "//Maya ASCII 2026 scene\ncreateNode transform -n \"a\"\n",
    )
    .unwrap();
    let o = msc(&[input.to_str().unwrap()]);
    assert_eq!(o.status.code(), Some(1));
    let err = stderr(&o);
    assert!(err.contains("broken.ma") && err.contains("line"), "{err}");
    assert!(!dir.join("broken.usda").exists());
}

/// Converts the animated fixture with `extra` options and returns the `.usda`.
fn convert_anim(name: &str, extra: &[&str]) -> String {
    let dir = work_dir(name);
    let output = dir.join("two_joints_anim.usda");
    let input = common::fixture("two_joints_anim.ma");
    let mut args = vec![input.to_str().unwrap(), "-o", output.to_str().unwrap()];
    args.extend_from_slice(extra);
    let o = msc(&args);
    assert_eq!(o.status.code(), Some(0), "{}", stderr(&o));
    std::fs::read_to_string(&output).unwrap()
}

#[test]
fn animation_is_baked_over_the_playback_range_by_default() {
    let text = convert_anim("anim_default", &[]);
    assert!(text.contains("startTimeCode = 1\n"), "{text}");
    assert!(text.contains("endTimeCode = 30\n"), "{text}");
    assert!(text.contains("timeSamples"), "{text}");
}

#[test]
fn frame_range_option_overrides_the_playback_range() {
    let text = convert_anim("anim_range", &["--frame-range", "5:10"]);
    assert!(text.contains("startTimeCode = 5\n"), "{text}");
    assert!(text.contains("endTimeCode = 10\n"), "{text}");
    assert!(text.contains("        10: "), "{text}");
    assert!(!text.contains("        11: "), "{text}");
}

#[test]
fn no_anim_writes_the_scene_without_animation() {
    let text = convert_anim("anim_none", &["--no-anim"]);
    for absent in ["TimeCode", "timeSamples", "SkelAnimation"] {
        assert!(!text.contains(absent), "{absent}:\n{text}");
    }
    assert!(text.contains(r#"def Skeleton "#), "{text}");
}

#[test]
fn no_skin_writes_the_meshes_without_skeletons() {
    let text = convert_anim("skin_none", &["--no-skin"]);
    for absent in ["Skel", "skel:", "joint"] {
        assert!(!text.contains(absent), "{absent}:\n{text}");
    }
    assert!(text.contains("def Mesh \"bodyShape\""), "{text}");
    // The transform above the mesh keeps its animation.
    assert!(text.contains("xformOp:transform.timeSamples"), "{text}");
}

#[test]
fn no_skin_keeps_meshes_below_joints_in_place() {
    let dir = work_dir("skin_none_parented");
    let input = dir.join("prop.ma");
    let scene = std::fs::read_to_string(common::fixture("cube.ma")).unwrap();
    let cube = "createNode transform -n \"pCube1\"";
    assert!(scene.contains(cube));
    let scene = scene.replace(
        cube,
        "createNode joint -n \"hand\";\n\tsetAttr \".t\" -type \"double3\" 0 7 0 ;\n\
         createNode joint -n \"finger\" -p \"hand\";\n\
         createNode transform -n \"pCube1\" -p \"hand\"",
    );
    std::fs::write(&input, scene).unwrap();
    let o = msc(&[input.to_str().unwrap(), "--no-skin"]);
    assert_eq!(o.status.code(), Some(0), "{}", stderr(&o));
    let text = std::fs::read_to_string(dir.join("prop.usda")).unwrap();
    assert!(text.contains("def Xform \"hand\""), "{text}");
    assert!(text.contains("(0, 7, 0, 1)"), "{text}");
    assert!(!text.contains("finger") && !text.contains("Skel"), "{text}");
}

/// A 4-byte wide IFF chunk: tag, size, data, padding.
fn chunk(tag: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut out = tag.to_vec();
    out.extend((data.len() as u32).to_be_bytes());
    out.extend(data);
    out.resize(out.len().next_multiple_of(4), 0);
    out
}

#[test]
fn unread_mb_parts_are_listed_and_the_conversion_goes_on() {
    let dir = work_dir("mb_unread");
    let input = dir.join("scene.mb");
    let node = |code: &[u8], name: &str, attrs: &[u8]| {
        let crea = chunk(b"CREA", format!("\u{8}{name}\0").as_bytes());
        chunk(b"FOR4", &[code, &crea, attrs].concat())
    };
    let unknown = [chunk(b"QQQQ", b"abc\0 ?"), chunk(b"QQQQ", b"def\0 ?")].concat();
    let body = [
        b"Maya".to_vec(),
        chunk(b"FOR4", b"HEAD"),
        node(b"ZZZZ", "mystery", b""),
        node(b"JOIN", "joint1", &unknown),
        node(b"JOIN", "joint2", b""),
    ]
    .concat();
    std::fs::write(&input, chunk(b"FOR4", &body)).unwrap();

    let o = msc(&[input.to_str().unwrap()]);
    let err = stderr(&o);
    assert_eq!(o.status.code(), Some(0), "{err}");
    for expected in [
        "1 nodes of unknown type ZZZZ kept without a type: mystery;",
        "2 QQQQ chunks not read (attribute values of an unknown type): .abc, .def;",
    ] {
        assert!(err.contains(expected), "missing {expected:?}:\n{err}");
    }
    assert!(!err.contains("QQQQ chunk of node"), "{err}");
    let text = std::fs::read_to_string(dir.join("scene.usda")).unwrap();
    for name in ["joint1", "joint2"] {
        assert!(text.contains(&format!("def Skeleton \"{name}\"")), "{text}");
    }

    // -v: every chunk with its tag and offset.
    let err = stderr(&msc(&[input.to_str().unwrap(), "-v"]));
    let lines: Vec<&str> = err
        .lines()
        .filter(|l| l.contains("QQQQ chunk of node joint1, ."))
        .collect();
    assert_eq!(lines.len(), 2, "{err}");
    assert!(lines.iter().all(|l| l.contains("offset 0x")), "{err}");
}
