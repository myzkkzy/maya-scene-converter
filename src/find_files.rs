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
//! A name that differs only in upper and lower case is the same file, as on
//! Windows; the exact name comes first where both exist. The path that is
//! returned has the names as they are on the disk, so that the USD also works
//! on a system that tells them apart.

use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};

/// The folder of the images in a Maya project.
const IMAGES_DIR: &str = "sourceimages";

/// The longest end of a path that is looked up, in names. Only a damaged
/// scene has more folders than this below the project's folder.
const MAX_END: usize = 16;

/// Finds files, and remembers the folders it has listed.
#[derive(Default)]
pub(crate) struct FileFinder {
    listings: HashMap<PathBuf, Listing>,
}

/// The names in a folder by their lower case form, sorted.
type Listing = HashMap<String, Vec<PathBuf>>;

impl FileFinder {
    /// The absolute path of the file that `file` in a scene names, if it
    /// exists. `scene_dir` is the scene's absolute folder.
    pub fn find(&mut self, file: &str, scene_dir: &Path) -> Option<PathBuf> {
        let file = file.replace('\\', "/");
        let (drive, names) = split(&file);
        self.find_as_written(&file, drive, &names, scene_dir)
            .or_else(|| self.find_by_end(&names, scene_dir))
            .map(|p| normalize(&std::path::absolute(&p).unwrap_or(p)))
    }

    fn find_as_written(
        &mut self,
        file: &str,
        drive: bool,
        names: &[&str],
        scene_dir: &Path,
    ) -> Option<PathBuf> {
        let path = Path::new(file);
        if path.has_root() {
            if path.is_file() {
                return Some(as_on_disk(path, names.len()));
            }
            return self.any_case(Path::new("/"), names);
        }
        // A Windows path on another system.
        if drive {
            return None;
        }
        scene_dir
            .ancestors()
            .find_map(|dir| self.find_in(dir, names))
    }

    fn find_by_end(&mut self, names: &[&str], scene_dir: &Path) -> Option<PathBuf> {
        let after_parents = names.iter().rposition(|n| *n == "..").map_or(0, |i| i + 1);
        let first = after_parents.max(names.len().saturating_sub(MAX_END));
        let dirs: Vec<PathBuf> = scene_dir
            .ancestors()
            .flat_map(|dir| [dir.to_path_buf(), dir.join(IMAGES_DIR)])
            .filter(|dir| dir.is_dir())
            .collect();
        (first..names.len()).find_map(|start| {
            dirs.iter()
                .find_map(|dir| self.find_in(dir, &names[start..]))
        })
    }

    /// The file `names` (folders and a file name) in `dir`.
    fn find_in(&mut self, dir: &Path, names: &[&str]) -> Option<PathBuf> {
        let exact = dir.join(names.join("/"));
        if exact.is_file() {
            return Some(as_on_disk(&exact, names.len()));
        }
        self.any_case(dir, names)
    }

    /// [`Self::find_in`] without regard to case, name by name.
    fn any_case(&mut self, dir: &Path, names: &[&str]) -> Option<PathBuf> {
        // The file system has already compared without case.
        if cfg!(windows) {
            return None;
        }
        let (name, rest) = names.split_first()?;
        let mut candidates = match *name {
            ".." => vec![dir.join(name)],
            name => self
                .listing(dir)
                .get(&name.to_lowercase())
                .cloned()
                .unwrap_or_default(),
        };
        // `false` sorts first: the exact name.
        candidates.sort_by_key(|p| p.file_name().is_none_or(|n| n != *name));
        candidates.into_iter().find_map(|path| {
            if rest.is_empty() {
                Some(path).filter(|p| p.is_file())
            } else {
                self.any_case(&path, rest)
            }
        })
    }

    /// What is in `dir`; empty when it cannot be read.
    fn listing(&mut self, dir: &Path) -> &Listing {
        self.listings.entry(dir.to_path_buf()).or_insert_with(|| {
            let mut listing = Listing::new();
            for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                let key = entry.file_name().to_string_lossy().to_lowercase();
                listing.entry(key).or_default().push(entry.path());
            }
            listing.values_mut().for_each(|paths| paths.sort());
            listing
        })
    }
}

/// `path` with its last `count` names as they are on the disk, for the systems
/// that find a file by a name in another case.
fn as_on_disk(path: &Path, count: usize) -> PathBuf {
    if !cfg!(any(windows, target_os = "macos")) {
        return path.to_path_buf();
    }
    let Ok(real) = path.canonicalize() else {
        return path.to_path_buf();
    };
    // Stops at a link, whose target has another name.
    let names: Vec<_> = path
        .iter()
        .rev()
        .zip(real.iter().rev())
        .take(count)
        .take_while(|(a, b)| {
            a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
        })
        .map(|(_, real)| real)
        .collect();
    let mut out: PathBuf = path.ancestors().nth(names.len()).unwrap_or(path).into();
    out.extend(names.iter().rev());
    out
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
        let path = FileFinder::default().find(file, &root.join("scenes"))?;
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

    #[test]
    fn case_does_not_matter() {
        let root = project(
            "case",
            &["scenes/a.ma", "SourceImages/Hero/Skin_テクスチャÉ.PNG"],
        );
        let expected = Some("SourceImages/Hero/Skin_テクスチャÉ.PNG");
        for file in [
            r"Q:\proj\sourceimages\HERO\skin_テクスチャé.png",
            "sourceimages/hero/SKIN_テクスチャÉ.png",
            r"..\SOURCEIMAGES\hero\skin_テクスチャé.png",
        ] {
            assert_eq!(found(&root, file).as_deref(), expected, "{file}");
        }
        // Absolute, and there except for the case.
        let absolute = root.join("sourceimages/hero/skin_テクスチャé.png");
        let absolute = absolute.to_string_lossy();
        assert_eq!(found(&root, &absolute).as_deref(), expected);
    }

    /// Only where the file system tells them apart.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_exact_case_comes_first() {
        let root = project(
            "exact_case",
            &[
                "scenes/a.ma",
                "Tex/a.png",
                "tex/A.png",
                "tex/a.png",
                "TEX/b.png",
            ],
        );
        let find = |file: &str| {
            let path = FileFinder::default().find(file, &root.join("scenes"));
            path.map(|p| p.strip_prefix(&root).unwrap().to_str().unwrap().to_string())
        };
        assert_eq!(find("tex/a.png").as_deref(), Some("tex/a.png"));
        assert_eq!(find("tex/A.png").as_deref(), Some("tex/A.png"));
        assert_eq!(find("Tex/A.png").as_deref(), Some("Tex/a.png"));
        // In the only folder that has it.
        assert_eq!(find("tex/B.png").as_deref(), Some("TEX/b.png"));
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
