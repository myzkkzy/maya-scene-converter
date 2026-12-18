//! Texture files on disk: finding the files the scene names, and the paths
//! written to USD (ADR 0019).
//!
//! - A path in the scene is looked up as written when it is absolute, and
//!   otherwise relative to the scene's folder and each folder above it (Maya
//!   writes paths relative to the project root). When that fails, a file
//!   with the same name is looked for in those folders and their
//!   `sourceimages` folders.
//! - A file that is found is written relative to the output's folder
//!   (`./` or `../`), or absolute when no relative path exists (another
//!   drive). With `--copy-textures` it is copied to `textures/` next to the
//!   output and written as `./textures/<name>`.
//! - A file that is not found is written as in the scene, with a warning.

use std::collections::{HashMap, HashSet};
use std::path::{Component, Path, PathBuf};

use crate::error::{Error, Result};
use crate::scene::model::Material;

/// The folder next to the output that `--copy-textures` copies into.
pub const COPY_DIR: &str = "textures";

/// Sets [`crate::scene::model::Texture::asset`] of every texture of
/// `materials` for a scene at `scene` written to `output`, copying the files
/// when `copy` is set.
pub fn place_textures(
    materials: &mut [Material],
    scene: &Path,
    output: &Path,
    copy: bool,
    warnings: &mut Vec<String>,
) -> Result<()> {
    let scene_dir = parent(scene);
    let output_dir = parent(output);
    let mut assets: HashMap<String, String> = HashMap::new();
    let mut copies = Copies::default();
    let textures = materials
        .iter_mut()
        .flat_map(|m| m.surface.textures.iter_mut());
    for texture in textures {
        if let Some(asset) = assets.get(&texture.file) {
            texture.asset.clone_from(asset);
            continue;
        }
        let asset = match find(&texture.file, &scene_dir) {
            None => {
                warnings.push(format!(
                    "texture {} ({}) not found; written as in the scene",
                    texture.file, texture.name
                ));
                texture.file.replace('\\', "/")
            }
            Some(source) if copy => copies.copy(&source, &output_dir)?,
            Some(source) => relative(&output_dir, &source)
                .unwrap_or_else(|| source.to_string_lossy().replace('\\', "/")),
        };
        texture.asset.clone_from(&asset);
        assets.insert(texture.file.clone(), asset);
    }
    Ok(())
}

/// The absolute, normalized folder that holds `path`.
fn parent(path: &Path) -> PathBuf {
    let path = normalize(&std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf()));
    path.parent().map(Path::to_path_buf).unwrap_or(path)
}

/// The file that the scene's texture path `file` names, if it exists.
fn find(file: &str, scene_dir: &Path) -> Option<PathBuf> {
    let path = PathBuf::from(file.replace('\\', "/"));
    let found = if path.has_root() {
        Some(path.clone()).filter(|p| p.is_file())
    } else {
        scene_dir
            .ancestors()
            .map(|dir| dir.join(&path))
            .find(|p| p.is_file())
    };
    found
        .or_else(|| {
            let name = path.file_name()?;
            scene_dir
                .ancestors()
                .flat_map(|dir| [dir.join(name), dir.join("sourceimages").join(name)])
                .find(|p| p.is_file())
        })
        .map(|p| normalize(&std::path::absolute(&p).unwrap_or(p)))
}

/// Removes `.` and resolves `..` without touching the file system.
fn normalize(path: &Path) -> PathBuf {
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

/// `to` relative to the folder `from` (both absolute), written with `/` and
/// starting with `./` or `../`. `None` when they share no root.
fn relative(from: &Path, to: &Path) -> Option<String> {
    let from: Vec<_> = from.components().collect();
    let to: Vec<_> = to.components().collect();
    let common = from
        .iter()
        .zip(&to)
        .take_while(|(a, b)| same_component(a, b))
        .count();
    if !has_root(&from[..common]) {
        return None;
    }
    let mut parts: Vec<String> = vec!["..".to_string(); from.len() - common];
    if parts.is_empty() {
        parts.push(".".to_string());
    }
    parts.extend(
        to[common..]
            .iter()
            .map(|c| c.as_os_str().to_string_lossy().into_owned()),
    );
    Some(parts.join("/"))
}

fn has_root(components: &[Component]) -> bool {
    components.iter().any(|c| matches!(c, Component::RootDir))
}

/// Path components compare without case on Windows.
fn same_component(a: &Component, b: &Component) -> bool {
    if cfg!(windows) {
        a.as_os_str()
            .to_string_lossy()
            .eq_ignore_ascii_case(&b.as_os_str().to_string_lossy())
    } else {
        a == b
    }
}

/// Files copied by `--copy-textures`, so each source is copied once and
/// different files with the same name get different names.
#[derive(Default)]
struct Copies {
    names: HashMap<PathBuf, String>,
    taken: HashSet<String>,
}

impl Copies {
    /// Copies `source` into `textures/` in `output_dir` and returns its USD
    /// path.
    fn copy(&mut self, source: &Path, output_dir: &Path) -> Result<String> {
        let key = source
            .canonicalize()
            .unwrap_or_else(|_| source.to_path_buf());
        if let Some(name) = self.names.get(&key) {
            return Ok(format!("./{COPY_DIR}/{name}"));
        }
        let name = self.free_name(source);
        let dir = output_dir.join(COPY_DIR);
        let destination = dir.join(&name);
        std::fs::create_dir_all(&dir).map_err(|e| Error::Write {
            path: dir.clone(),
            source: e,
        })?;
        let same = destination.canonicalize().is_ok_and(|d| d == key);
        if !same {
            std::fs::copy(source, &destination).map_err(|e| Error::Write {
                path: destination.clone(),
                source: e,
            })?;
        }
        self.names.insert(key, name.clone());
        Ok(format!("./{COPY_DIR}/{name}"))
    }

    /// `source`'s file name, or `<stem>_1.<ext>`, ... when it is taken.
    fn free_name(&mut self, source: &Path) -> String {
        let file_name = source
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let (stem, ext) = match file_name.rsplit_once('.') {
            Some((stem, ext)) if !stem.is_empty() => (stem.to_string(), format!(".{ext}")),
            _ => (file_name.clone(), String::new()),
        };
        let mut name = file_name;
        let mut n = 1;
        while self.taken.contains(&name.to_ascii_lowercase()) {
            name = format!("{stem}_{n}{ext}");
            n += 1;
        }
        self.taken.insert(name.to_ascii_lowercase());
        name
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn abs(p: &str) -> PathBuf {
        if cfg!(windows) {
            PathBuf::from(format!("C:{p}"))
        } else {
            PathBuf::from(p)
        }
    }

    #[test]
    fn relative_paths_start_with_a_dot() {
        assert_eq!(
            relative(&abs("/p/out"), &abs("/p/out/tex/a.png")).as_deref(),
            Some("./tex/a.png")
        );
        assert_eq!(
            relative(&abs("/p/out/usd"), &abs("/p/sourceimages/a.png")).as_deref(),
            Some("../../sourceimages/a.png")
        );
    }

    #[cfg(windows)]
    #[test]
    fn no_relative_path_across_drives() {
        assert_eq!(
            relative(Path::new("C:/p/out"), Path::new("D:/tex/a.png")),
            None
        );
        assert_eq!(
            relative(Path::new("c:/P/out"), Path::new("C:/p/tex/a.png")).as_deref(),
            Some("../tex/a.png")
        );
    }

    #[test]
    fn normalize_resolves_dots() {
        assert_eq!(normalize(&abs("/p/./a/../b")), abs("/p/b"));
    }

    #[test]
    fn copies_get_unique_names() {
        let mut copies = Copies::default();
        assert_eq!(copies.free_name(Path::new("a/tex.png")), "tex.png");
        assert_eq!(copies.free_name(Path::new("b/tex.png")), "tex_1.png");
        assert_eq!(copies.free_name(Path::new("c/TEX.png")), "TEX_2.png");
    }
}
