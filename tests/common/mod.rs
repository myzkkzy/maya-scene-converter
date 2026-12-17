//! Helpers shared by the integration tests (docs/testing.md).

#![allow(dead_code)] // Each test crate uses a different subset.

use std::path::{Path, PathBuf};

use msc::InputKind;

/// Environment variable naming the folder of local, untracked scenes (ADR 0008).
pub const SAMPLES_ENV: &str = "MSC_SAMPLES_DIR";

/// Repository root (where Cargo.toml is).
pub fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// `tests/fixtures/`: hand-written scenes committed to the repository.
pub fn fixtures_dir() -> PathBuf {
    repo_root().join("tests").join("fixtures")
}

/// Path of one fixture, e.g. `fixture("cube.ma")`.
pub fn fixture(name: &str) -> PathBuf {
    fixtures_dir().join(name)
}

/// `out/`: untracked folder for conversion results.
pub fn out_dir() -> PathBuf {
    repo_root().join("out")
}

/// The folder in `MSC_SAMPLES_DIR`, resolved against the repository root
/// when relative. `None` when the variable is unset or empty.
pub fn samples_dir() -> Option<PathBuf> {
    let value = std::env::var_os(SAMPLES_ENV)?;
    if value.is_empty() {
        return None;
    }
    let path = PathBuf::from(value);
    Some(if path.is_absolute() {
        path
    } else {
        repo_root().join(path)
    })
}

/// All `.ma` / `.mb` files under `dir`, recursively, sorted for stable output.
pub fn find_scenes(dir: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut scenes = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(current) = stack.pop() {
        for entry in std::fs::read_dir(&current)? {
            let path = entry?.path();
            if path.is_dir() {
                stack.push(path);
            } else if InputKind::from_extension(&path).is_some() {
                scenes.push(path);
            }
        }
    }
    scenes.sort();
    Ok(scenes)
}

/// Output path under `out_root` mirroring `scene`'s place under `input_root`,
/// with the extension replaced, e.g. `samples/ma/a.ma` -> `out/samples/ma/a.usda`.
pub fn mirrored_output(scene: &Path, input_root: &Path, out_root: &Path, ext: &str) -> PathBuf {
    let relative = scene.strip_prefix(input_root).unwrap_or(scene);
    let base = input_root
        .file_name()
        .map(PathBuf::from)
        .unwrap_or_default();
    out_root.join(base).join(relative).with_extension(ext)
}
