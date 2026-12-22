//! Converting a folder of scenes (#25).
//!
//! Each scene is converted on its own: one that fails does not stop the
//! others. The outputs keep the folder structure of the input.

use std::collections::HashSet;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};

use crate::error::{Error, Result};
use crate::options::{ConvertOptions, InputKind};
use crate::report::Report;
use crate::texture_files::CopiedTextures;

/// What happened to one scene (or to a subfolder that cannot be read).
#[derive(Debug)]
pub struct BatchItem {
    /// Path relative to the input folder.
    pub path: PathBuf,
    pub result: Result<Report>,
}

/// Converts every `.ma` / `.mb` scene in the folder `input`, and in its
/// subfolders with [`ConvertOptions::recursive`], in the order of their paths.
///
/// `scenes/a/b.ma` is written to `<output>/a/b.usda`, or next to the scene
/// without [`ConvertOptions::output`]. When a `.ma` and a `.mb` scene of a
/// folder have the same name, the `.mb` is written as `<name>_mb.usda`.
///
/// `done` is called after each scene. Fails only when nothing can be
/// converted at all: the folder is unreadable or has no scenes, or the
/// output is not a folder.
pub fn convert_folder(
    input: &Path,
    options: &ConvertOptions,
    done: &mut dyn FnMut(&BatchItem),
) -> Result<Vec<BatchItem>> {
    if let Some(output) = &options.output {
        let file_name = output
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("usda") || e.eq_ignore_ascii_case("usdz"));
        if output.is_file() || (file_name && !output.is_dir()) {
            return Err(Error::OutputNotFolder(output.clone()));
        }
    }
    let mut found = Vec::new();
    find_scenes(input, Path::new(""), options.recursive, &mut found).map_err(|source| {
        Error::Io {
            path: input.to_path_buf(),
            source,
        }
    })?;
    if found.is_empty() {
        return Err(Error::NoScenes {
            path: input.to_path_buf(),
            hint: if options.recursive {
                ""
            } else {
                " (use --recursive to look in subfolders)"
            },
        });
    }

    let output_root = options.output.as_deref().unwrap_or(input);
    let mut taken = HashSet::new();
    let mut copied = CopiedTextures::default();
    let mut items = Vec::with_capacity(found.len());
    for Found { path, error } in found {
        let result = match error {
            Some(source) => Err(Error::Io {
                path: input.join(&path),
                source,
            }),
            None => {
                let name = output_name(&path, options.format.extension(), &mut taken);
                let output = output_root.join(name);
                let scene = input.join(&path);
                // A bug met by one scene must not stop the others. The panic
                // message itself goes to stderr.
                catch_unwind(AssertUnwindSafe(|| {
                    crate::convert_scene(&scene, &output, options, &mut copied)
                }))
                .unwrap_or_else(|_| Err(Error::Internal(scene.clone())))
            }
        };
        let item = BatchItem { path, result };
        done(&item);
        items.push(item);
    }
    Ok(items)
}

/// A scene, or a subfolder that cannot be read.
struct Found {
    /// Relative to the input folder.
    path: PathBuf,
    error: Option<std::io::Error>,
}

/// Collects the scenes of the folder `root/dir`, sorted, then those of its
/// subfolders. Links to folders are not followed, so there are no loops.
fn find_scenes(
    root: &Path,
    dir: &Path,
    recursive: bool,
    found: &mut Vec<Found>,
) -> std::io::Result<()> {
    let mut scenes = Vec::new();
    let mut folders = Vec::new();
    for entry in std::fs::read_dir(root.join(dir))? {
        let entry = entry?;
        let path = dir.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            folders.push(path);
        } else if InputKind::from_extension(&path).is_some() && entry.path().is_file() {
            scenes.push(path);
        }
    }
    scenes.sort();
    folders.sort();
    found.extend(scenes.into_iter().map(|path| Found { path, error: None }));
    if recursive {
        for folder in folders {
            if let Err(error) = find_scenes(root, &folder, recursive, found) {
                found.push(Found {
                    path: folder,
                    error: Some(error),
                });
            }
        }
    }
    Ok(())
}

/// The output path for the scene `path`, both relative: the extension
/// replaced by `ext`. A name that another scene has already taken gets the
/// scene's extension (`a.mb` -> `a_mb.usda`), and then a number.
fn output_name(path: &Path, ext: &str, taken: &mut HashSet<String>) -> PathBuf {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let scene_ext = path.extension().unwrap_or_default().to_string_lossy();
    let mut output = path.with_extension(ext);
    let mut n = 1;
    // Compared without case, as Windows does.
    while !taken.insert(output.to_string_lossy().to_lowercase()) {
        let number = if n == 1 {
            String::new()
        } else {
            format!("_{n}")
        };
        output = path.with_file_name(format!("{stem}_{scene_ext}{number}.{ext}"));
        n += 1;
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn output_names_do_not_collide() {
        let mut taken = HashSet::new();
        let names: Vec<_> = ["a.ma", "a.mb", "a_mb.ma", "A_MB.mb", "x/a.ma", "b.c.ma"]
            .iter()
            .map(|p| output_name(Path::new(p), "usda", &mut taken))
            .collect();
        let expected = [
            "a.usda",
            "a_mb.usda",
            "a_mb_ma.usda",
            "A_MB_mb.usda",
            "x/a.usda",
            "b.c.usda",
        ];
        assert_eq!(names, expected.map(PathBuf::from));
    }
}
