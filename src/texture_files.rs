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
//!   output and written as `./textures/<name>`. Another file that is there
//!   already is kept, and the copy gets a number.
//! - For `.usdz` output it goes into the package as `textures/<name>` and is
//!   written as `./textures/<name>` (ADR 0023).
//! - A file that is not found is written as in the scene, with a warning.

use std::collections::{HashMap, HashSet};
use std::path::{Component, Path, PathBuf};

use crate::error::{Error, Result};
use crate::scene::model::Material;

/// The folder next to the output that `--copy-textures` copies into, and the
/// folder of the textures in a `.usdz` package.
pub const COPY_DIR: &str = "textures";

/// Extensions of the images that the usdz specification allows.
const USDZ_IMAGES: [&str; 5] = ["png", "jpg", "jpeg", "exr", "avif"];

/// What to do with the texture files that are found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Placement {
    /// Leave them where they are.
    Reference,
    /// Copy them next to the output (`--copy-textures`).
    Copy,
    /// Put them into the `.usdz` package.
    Package,
}

/// A texture file that goes into the `.usdz` package.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Packaged {
    /// Path in the package.
    pub name: String,
    pub source: PathBuf,
}

/// Sets [`crate::scene::model::Texture::asset`] of every texture of
/// `materials` for a scene at `scene`, with the files it `references`, written to `output`. Returns the files to
/// pack for [`Placement::Package`], and nothing otherwise.
pub fn place_textures(
    materials: &mut [Material],
    scene: &Path,
    references: &[PathBuf],
    output: &Path,
    placement: Placement,
    copied: &mut CopiedTextures,
    warnings: &mut Vec<String>,
) -> Result<Vec<Packaged>> {
    let mut dirs = vec![parent(scene)];
    for file in references {
        let dir = parent(file);
        if !dirs.contains(&dir) {
            dirs.push(dir);
        }
    }
    let output_dir = parent(output);
    let mut assets: HashMap<String, String> = HashMap::new();
    let mut in_package = Names::default();
    let mut packaged = Vec::new();
    let textures = materials
        .iter_mut()
        .flat_map(|m| m.surface.textures.iter_mut());
    for texture in textures {
        if let Some(asset) = assets.get(&texture.file) {
            texture.asset.clone_from(asset);
            continue;
        }
        let asset = match dirs.iter().find_map(|dir| find(&texture.file, dir)) {
            None => {
                warnings.push(format!(
                    "texture {} ({}) not found; written as in the scene",
                    texture.file, texture.name
                ));
                texture.file.replace('\\', "/")
            }
            Some(source) => match placement {
                Placement::Reference => relative(&output_dir, &source)
                    .unwrap_or_else(|| source.to_string_lossy().replace('\\', "/")),
                Placement::Copy => {
                    let names = copied.0.entry(output_dir.clone()).or_default();
                    let dir = output_dir.join(COPY_DIR);
                    let (name, new) = names.name(&source, |name| {
                        let there = dir.join(name);
                        there.exists() && !same_content(&source, &there)
                    });
                    if new {
                        if !source.file_name().is_some_and(|n| n == name.as_str()) {
                            warnings.push(format!(
                                "texture {} ({}): another file with its name is in {COPY_DIR}; \
                                 it is copied as {name}",
                                texture.file, texture.name
                            ));
                        }
                        copy(&source, &output_dir, &name)?;
                    }
                    format!("./{COPY_DIR}/{name}")
                }
                Placement::Package => {
                    let (name, new) = in_package.name(&source, |_| false);
                    if new {
                        let ext = source.extension().unwrap_or_default().to_string_lossy();
                        if !USDZ_IMAGES.iter().any(|e| ext.eq_ignore_ascii_case(e)) {
                            warnings.push(format!(
                                "texture {} ({}) is not a png, jpg, exr or avif file; it is \
                                 packed, but not every application can show it",
                                texture.file, texture.name
                            ));
                        }
                        packaged.push(Packaged {
                            name: format!("{COPY_DIR}/{name}"),
                            source,
                        });
                    }
                    format!("./{COPY_DIR}/{name}")
                }
            },
        };
        texture.asset.clone_from(&asset);
        assets.insert(texture.file.clone(), asset);
    }
    Ok(packaged)
}

/// The absolute, normalized folder that holds `path`.
pub(crate) fn parent(path: &Path) -> PathBuf {
    let path = normalize(&std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf()));
    path.parent().map(Path::to_path_buf).unwrap_or(path)
}

/// The file that the path `file` in a scene names, if it exists (textures and
/// referenced scenes).
pub(crate) fn find(file: &str, scene_dir: &Path) -> Option<PathBuf> {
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

/// Whether the files have the same bytes. `false` when one cannot be read.
fn same_content(a: &Path, b: &Path) -> bool {
    let len = |p: &Path| p.metadata().ok().filter(|m| m.is_file()).map(|m| m.len());
    match (len(a), len(b)) {
        (Some(x), Some(y)) if x == y => {
            matches!((std::fs::read(a), std::fs::read(b)), (Ok(x), Ok(y)) if x == y)
        }
        _ => false,
    }
}

/// Copies `source` to `textures/<name>` in `output_dir`.
fn copy(source: &Path, output_dir: &Path, name: &str) -> Result<()> {
    let dir = output_dir.join(COPY_DIR);
    let destination = dir.join(name);
    std::fs::create_dir_all(&dir).map_err(|e| Error::Write {
        path: dir.clone(),
        source: e,
    })?;
    // Also true when the destination is the source.
    if !same_content(source, &destination) {
        std::fs::copy(source, &destination).map_err(|e| Error::Write {
            path: destination,
            source: e,
        })?;
    }
    Ok(())
}

/// Files copied by `--copy-textures` in one run, by output folder, so that
/// scenes written to the same folder do not overwrite each other's textures.
#[derive(Default)]
pub struct CopiedTextures(HashMap<PathBuf, Names>);

/// Names of the files copied or packed, so each source is used once and
/// different files with the same name get different names.
#[derive(Default)]
struct Names {
    names: HashMap<PathBuf, String>,
    taken: HashSet<String>,
}

impl Names {
    /// The name for `source`, and whether this is its first use. Names that
    /// are `occupied` are not used.
    fn name(&mut self, source: &Path, occupied: impl Fn(&str) -> bool) -> (String, bool) {
        let key = source
            .canonicalize()
            .unwrap_or_else(|_| source.to_path_buf());
        if let Some(name) = self.names.get(&key) {
            return (name.clone(), false);
        }
        let name = self.free_name(source, occupied);
        self.names.insert(key, name.clone());
        (name, true)
    }

    /// `source`'s file name, or `<stem>_1.<ext>`, ... when it is taken.
    fn free_name(&mut self, source: &Path, occupied: impl Fn(&str) -> bool) -> String {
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
        while self.taken.contains(&name.to_ascii_lowercase()) || occupied(&name) {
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
        let mut copies = Names::default();
        assert_eq!(
            copies.free_name(Path::new("a/tex.png"), |_| false),
            "tex.png"
        );
        assert_eq!(
            copies.free_name(Path::new("b/tex.png"), |_| false),
            "tex_1.png"
        );
        assert_eq!(
            copies.free_name(Path::new("c/TEX.png"), |_| false),
            "TEX_2.png"
        );
    }
}
