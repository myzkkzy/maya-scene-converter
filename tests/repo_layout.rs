//! Guards the files that must never be committed (ADR 0008).

mod common;

#[test]
fn local_data_folders_and_settings_are_git_ignored() {
    let gitignore = std::fs::read_to_string(common::repo_root().join(".gitignore")).unwrap();
    let lines: Vec<&str> = gitignore.lines().map(str::trim).collect();
    for required in ["/samples", "/out", "/target", "CLAUDE.local.md"] {
        assert!(
            lines.contains(&required),
            ".gitignore must contain {required:?}"
        );
    }
}
