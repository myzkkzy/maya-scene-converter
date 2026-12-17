//! Runs the built `msc` executable as a user would.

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
fn conversion_reports_not_implemented_yet() {
    // Until issue #12, a valid input still fails clearly instead of writing nothing.
    let o = msc(&["src"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(stderr(&o).contains("not implemented"), "{}", stderr(&o));
}
