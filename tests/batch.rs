//! Folder conversion (#25), through the `msc` executable.

mod common;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const TWO_LINES: &str = "//Maya ASCII 2026 scene\ncreateNode transform -n \"a\"\n";

/// `scenes/` with scenes that convert, one that warns and ones that fail.
fn work_dir(name: &str) -> PathBuf {
    let dir = common::out_dir().join("batch").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    let scenes = dir.join("scenes");
    std::fs::create_dir_all(scenes.join("sub/deep")).unwrap();
    let cube = std::fs::read_to_string(common::fixture("cube.ma")).unwrap();
    for path in ["cube.ma", "sub/plain.ma", "sub/deep/last.ma"] {
        std::fs::write(scenes.join(path), &cube).unwrap();
    }
    std::fs::write(scenes.join("broken.ma"), TWO_LINES).unwrap();
    // An empty `Maya` form: converted with warnings.
    std::fs::write(scenes.join("cube.mb"), b"FOR4\0\0\0\x04Maya").unwrap();
    std::fs::write(scenes.join("sub/cut.mb"), b"FOR4").unwrap();
    std::fs::write(scenes.join("notes.txt"), "not a scene").unwrap();
    dir
}

fn msc(dir: &Path, args: &[&str]) -> (Option<i32>, String, String) {
    let Output {
        status,
        stdout,
        stderr,
    } = Command::new(env!("CARGO_BIN_EXE_msc"))
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    let text = |b: Vec<u8>| String::from_utf8(b).unwrap().replace('\\', "/");
    (status.code(), text(stdout), text(stderr))
}

/// The files below `dir`, relative, sorted.
fn files(dir: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for entry in std::fs::read_dir(d).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
            } else {
                let relative = path.strip_prefix(dir).unwrap();
                out.push(relative.to_string_lossy().replace('\\', "/"));
            }
        }
    }
    out.sort();
    out
}

/// The list at the end of stderr, without the reasons of failures.
fn list(stderr: &str) -> Vec<&str> {
    let (_, list) = stderr.rsplit_once("\n\n").expect("a list");
    list.lines()
        .map(|l| match l.strip_prefix("FAILED") {
            Some(_) => l.split_once(": ").expect("a reason").0,
            None => l,
        })
        .collect()
}

#[test]
fn failures_do_not_stop_the_others_and_are_listed() {
    let dir = work_dir("recursive");
    let (code, stdout, stderr) = msc(&dir, &["scenes", "--recursive", "-o", "usd"]);
    assert_eq!(code, Some(1), "{stderr}");
    let list = list(&stderr);
    assert_eq!(list[0], "FAILED   broken.ma", "{stderr}");
    assert_eq!(list[1], "ok       cube.ma");
    assert!(list[2].starts_with("warning  cube.mb ("), "{stderr}");
    assert_eq!(
        list[3..],
        [
            "FAILED   sub/cut.mb",
            "ok       sub/plain.ma",
            "ok       sub/deep/last.ma",
            "3 ok, 1 with warnings, 2 failed",
        ]
    );
    // Same folders as the input; the .mb does not overwrite the .ma's output.
    let outputs = [
        "cube.usda",
        "cube_mb.usda",
        "sub/deep/last.usda",
        "sub/plain.usda",
    ];
    assert_eq!(files(&dir.join("usd")), outputs);
    let mut printed: Vec<_> = stdout.lines().collect();
    printed.sort();
    assert_eq!(printed, outputs.map(|p| format!("usd/{p}")));
}

#[test]
fn subfolders_are_left_out_by_default() {
    let dir = work_dir("flat");
    std::fs::remove_file(dir.join("scenes/broken.ma")).unwrap();
    let (code, stdout, stderr) = msc(&dir, &["scenes", "--format", "usdz"]);
    // Warnings are not failures; the output is next to the input.
    assert_eq!(code, Some(0), "{stderr}");
    assert_eq!(stdout, "scenes/cube.usdz\nscenes/cube_mb.usdz\n");
    assert!(
        stderr.ends_with("1 ok, 1 with warnings, 0 failed\n"),
        "{stderr}"
    );
}

#[test]
fn unusable_folders_are_errors() {
    let dir = work_dir("unusable");
    std::fs::create_dir_all(dir.join("outer/inner")).unwrap();
    std::fs::write(dir.join("outer/inner/a.ma"), TWO_LINES).unwrap();
    for (args, message) in [
        (
            vec!["outer"],
            "no .ma or .mb files in outer (use --recursive",
        ),
        (
            vec!["scenes", "-o", "all.usda"],
            "the output must be a folder",
        ),
        (
            vec!["scenes", "-o", "scenes/notes.txt"],
            "the output must be a folder",
        ),
    ] {
        let (code, _, stderr) = msc(&dir, &args);
        assert_eq!(code, Some(1), "{args:?}");
        assert!(stderr.contains(message), "{args:?}: {stderr}");
    }
}

#[test]
fn copied_textures_of_different_scenes_do_not_overwrite_each_other() {
    let dir = common::out_dir().join("batch").join("textures");
    let _ = std::fs::remove_dir_all(&dir);
    let scene = std::fs::read_to_string(common::fixture("textured_cube.ma")).unwrap();
    // a.ma and b.ma use different files with the same name; c.ma uses a's.
    for (name, folder) in [("a", "one"), ("b", "two"), ("c", "one")] {
        std::fs::create_dir_all(dir.join("scenes").join(folder)).unwrap();
        std::fs::write(
            dir.join("scenes").join(folder).join("checker.png"),
            folder.as_bytes(),
        )
        .unwrap();
        let texture = format!("{folder}/checker.png");
        std::fs::write(
            dir.join("scenes").join(name).with_extension("ma"),
            scene.replace("textures/checker.png", &texture),
        )
        .unwrap();
    }
    let (code, _, stderr) = msc(&dir, &["scenes", "-o", "usd", "--copy-textures"]);
    assert_eq!(code, Some(0), "{stderr}");
    for (name, texture, content) in [
        ("a", "checker.png", "one"),
        ("b", "checker_1.png", "two"),
        ("c", "checker.png", "one"),
    ] {
        let text = std::fs::read_to_string(dir.join(format!("usd/{name}.usda"))).unwrap();
        assert!(text.contains(&format!("@./textures/{texture}@")), "{text}");
        let copied = std::fs::read_to_string(dir.join("usd/textures").join(texture)).unwrap();
        assert_eq!(copied, content);
    }
}
