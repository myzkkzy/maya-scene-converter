//! Finds the files that a scene names: textures and referenced scenes
//! (ADR 0019, ADR 0028).
//!
//! The scene may come from another computer, and from another operating
//! system: `C:\proj\sourceimages\hero\skin.png` names a file that is now in
//! `/home/me/proj/sourceimages/hero/`. A path is looked up in this order:
//!
//! 1. As written: an absolute path as it is, a relative one from the scene's
//!    folder and each folder above it (Maya writes paths relative to the
//!    project root).
//! 2. By its end, the longest first (`proj/sourceimages/hero/skin.png`, ...,
//!    `hero/skin.png`, `skin.png`), from the same folders and their
//!    `sourceimages` folders.
//!
//! Names are compared as the file system does: `Skin.png` and `skin.png` are
//! different files on Linux, and the same file on Windows.

use std::path::{Component, Path, PathBuf};

/// The folder of the images in a Maya project.
const IMAGES_DIR: &str = "sourceimages";

/// The longest end of a path that is looked up, in names. Only a damaged
/// scene has more folders than this below the project's folder.
const MAX_END: usize = 16;

/// The absolute path of the file that `file` in a scene names, if it exists.
/// `scene_dir` is the scene's absolute folder.
pub(crate) fn find(file: &str, scene_dir: &Path) -> Option<PathBuf> {
    let file = file.replace('\\', "/");
    let (drive, names) = split(&file);
    find_as_written(&file, drive, &names, scene_dir)
        .or_else(|| find_by_end(&names, scene_dir))
        .map(|p| normalize(&std::path::absolute(&p).unwrap_or(p)))
}

fn find_as_written(file: &str, drive: bool, names: &[&str], scene_dir: &Path) -> Option<PathBuf> {
    let path = Path::new(file);
    if path.has_root() {
        return Some(path.to_path_buf()).filter(|p| p.is_file());
    }
    // A Windows path on another system.
    if drive {
        return None;
    }
    let names = names.join("/");
    scene_dir
        .ancestors()
        .map(|dir| dir.join(&names))
        .find(|p| p.is_file())
}

fn find_by_end(names: &[&str], scene_dir: &Path) -> Option<PathBuf> {
    let after_parents = names.iter().rposition(|n| *n == "..").map_or(0, |i| i + 1);
    let first = after_parents.max(names.len().saturating_sub(MAX_END));
    let dirs: Vec<PathBuf> = scene_dir
        .ancestors()
        .flat_map(|dir| [dir.to_path_buf(), dir.join(IMAGES_DIR)])
        .filter(|dir| dir.is_dir())
        .collect();
    (first..names.len()).find_map(|start| {
        let end = names[start..].join("/");
        dirs.iter().map(|dir| dir.join(&end)).find(|p| p.is_file())
    })
}

/// The names in a path written with `/`, without its root, and whether it
/// starts with a drive (`C:`).
fn split(file: &str) -> (bool, Vec<&str>) {
    let (drive, rest) = match file.as_bytes() {
        [letter, b':', ..] if letter.is_ascii_alphabetic() => (true, &file[2..]),
        _ => (false, file),
    };
    let names = rest.split('/').filter(|n| !n.is_empty() && *n != ".");
    (drive, names.collect())
}

/// The absolute, normalized folder that holds `path`.
pub(crate) fn parent(path: &Path) -> PathBuf {
    let path = normalize(&std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf()));
    path.parent().map(Path::to_path_buf).unwrap_or(path)
}

/// Removes `.` and resolves `..` without touching the file system.
pub(crate) fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    out.push("..");
                }
            }
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An empty folder `out/find_files/<name>/` with `files` in it.
    fn project(name: &str, files: &[&str]) -> PathBuf {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("out/find_files")
            .join(name);
        let _ = std::fs::remove_dir_all(&dir);
        for file in files {
            let path = dir.join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, file).unwrap();
        }
        dir
    }

    /// What is found for `file` in a scene in `<root>/scenes`, below `root`.
    fn found(root: &Path, file: &str) -> Option<String> {
        let path = find(file, &root.join("scenes"))?;
        assert!(path.is_file(), "{}", path.display());
        let below = path
            .strip_prefix(root)
            .unwrap_or_else(|_| panic!("{file:?} gave {}", path.display()));
        Some(below.to_string_lossy().replace('\\', "/"))
    }

    #[test]
    fn paths_of_another_computer_are_found_by_their_end() {
        let root = project(
            "end",
            &[
                "scenes/a.ma",
                "sourceimages/skin.png",
                "sourceimages/hero/skin.png",
                "sourceimages/hero/4k/skin.png",
                "assets/props/box.ma",
            ],
        );
        for (file, expected) in [
            // Windows, with either separator, and Maya's `//` after the project.
            (
                r"Q:\work\proj\sourceimages\hero\skin.png",
                "sourceimages/hero/skin.png",
            ),
            (
                "Q:/work/proj//sourceimages/hero/4k/skin.png",
                "sourceimages/hero/4k/skin.png",
            ),
            // macOS and Linux.
            (
                "/Users/artist/proj/sourceimages/hero/skin.png",
                "sourceimages/hero/skin.png",
            ),
            // The project's image folder has another name.
            (
                "Q:/work/textures/hero/skin.png",
                "sourceimages/hero/skin.png",
            ),
            ("Q:/work/other/skin.png", "sourceimages/skin.png"),
            // Relative, from the project and from the scene.
            (r"sourceimages\hero\skin.png", "sourceimages/hero/skin.png"),
            (r"..\assets\props\box.ma", "assets/props/box.ma"),
            ("hero/skin.png", "sourceimages/hero/skin.png"),
            ("../../gone/hero/skin.png", "sourceimages/hero/skin.png"),
            // Variables that only Maya can resolve.
            ("$PROJ/assets/props/box.ma", "assets/props/box.ma"),
            ("Q:skin.png", "sourceimages/skin.png"),
        ] {
            assert_eq!(found(&root, file).as_deref(), Some(expected), "{file}");
        }
        for file in ["", "/", "Q:", r"Q:\", "..", "no_such_file.png", "Q:/hero"] {
            assert_eq!(found(&root, file), None, "{file}");
        }
    }

    /// Looking up a server takes seconds, so this only checks the names.
    #[test]
    fn network_paths_are_split_into_names() {
        assert_eq!(
            split("//server/share/./a.png"),
            (false, vec!["server", "share", "a.png"])
        );
    }

    /// Left to the file system (ADR 0028).
    #[cfg(target_os = "linux")]
    #[test]
    fn names_in_another_case_are_other_files() {
        let root = project(
            "case",
            &["scenes/a.ma", "sourceimages/skin.png", "tex/Skin.png"],
        );
        assert_eq!(
            found(&root, "tex/skin.png").as_deref(),
            Some("sourceimages/skin.png")
        );
        for file in ["sourceimages/SKIN.png", r"Q:\proj\Sourceimages\skin.PNG"] {
            assert_eq!(found(&root, file), None, "{file}");
        }
    }

    #[test]
    fn very_long_paths_end() {
        let root = project("long", &["scenes/a.ma", "sourceimages/a.png"]);
        let file = format!("Q:/{}a.png", "x/".repeat(100_000));
        assert_eq!(found(&root, &file).as_deref(), Some("sourceimages/a.png"));
    }

    #[test]
    fn normalize_resolves_dots() {
        let root = if cfg!(windows) { "C:/" } else { "/" };
        assert_eq!(
            normalize(&Path::new(root).join("p/./a/../b")),
            Path::new(root).join("p/b")
        );
    }
}
