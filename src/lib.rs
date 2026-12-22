//! Convert Maya scenes (.ma / .mb) to USD without Maya.
//!
//! Data flow (docs/architecture.md):
//! `.ma` / `.mb` -> [`scene`] node graph -> [`build`] model -> [`usd`] writer.

pub mod batch;
pub mod build;
pub mod error;
mod find_files;
pub mod ma;
pub mod mb;
pub mod options;
pub mod report;
pub mod scene;
pub mod texture_files;
pub mod usd;

pub use batch::{BatchItem, convert_folder};
pub use error::{Error, Result};
pub use options::{ConvertOptions, FrameRange, InputKind, OutputFormat};
pub use report::Report;

use std::path::{Path, PathBuf};

use texture_files::{CopiedTextures, Packaged, Placement};

/// Converts the scene at `input` to USD and writes it (docs/architecture.md).
///
/// The output goes to [`ConvertOptions::output`]: a file path, or a folder
/// (one that exists, or a path that ends in `/`) to write `<input name>.usda` (or `.usdz`) into. Without it, the output is written next
/// to the input with the extension replaced. Missing folders of the output
/// path are created. Warnings (things skipped or
/// approximated) are returned in the [`Report`]; they do not fail the
/// conversion.
///
/// Folders are converted with [`convert_folder`].
pub fn convert(input: &Path, options: &ConvertOptions) -> Result<Report> {
    let kind = InputKind::detect(input)?;
    log::debug!(
        "input: {} ({kind:?}), options: {options:?}",
        input.display()
    );
    if kind == InputKind::Directory {
        return Err(Error::InputIsFolder(input.to_path_buf()));
    }
    let output = output_path(input, options);
    convert_scene(input, &output, options, &mut CopiedTextures::default())
}

/// Stack of the thread that converts a scene. The hierarchy is walked by
/// recursion, up to [`build::dag::MAX_DEPTH`] levels; the main thread's stack
/// (1 MiB on Windows) is full after about 200.
const STACK_SIZE: usize = 256 << 20;

/// Converts one scene to the file `output`. `copied` holds the textures that
/// scenes of the same run have already copied.
fn convert_scene(
    input: &Path,
    output: &Path,
    options: &ConvertOptions,
    copied: &mut CopiedTextures,
) -> Result<Report> {
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .name("convert".into())
            .stack_size(STACK_SIZE)
            .spawn_scoped(scope, || convert_here(input, output, options, copied))
            .map_err(|source| Error::Io {
                path: input.to_path_buf(),
                source,
            })?
            .join()
            .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
    })
}

fn convert_here(
    input: &Path,
    output: &Path,
    options: &ConvertOptions,
    copied: &mut CopiedTextures,
) -> Result<Report> {
    let kind = InputKind::detect(input)?;
    if same_file(input, output) {
        return Err(Error::OutputIsInput(output.to_path_buf()));
    }
    check_extension(output, options.format)?;

    let (built, mut warnings) = read_scene(input, kind)?;
    log::info!(
        "{}: {} nodes, {} connections",
        input.display(),
        built.graph.len(),
        built.graph.connections().len()
    );
    warnings.extend(built.warnings.iter().cloned());
    let units = build::units::scene_units(&built.graph, &mut warnings);
    let hierarchy = build::dag::build_hierarchy(&built.graph, &mut warnings);
    let mut meshes = build::mesh::build_meshes(&built.graph, &mut warnings);
    let mut materials = build::shading::assign_materials(&built.graph, &mut meshes, &mut warnings);
    let mut skeletons = Vec::new();
    if options.skinning {
        skeletons = build::skin::build_skeletons(&built.graph, &hierarchy, &meshes, &mut warnings);
        build::skin::bind_skins(&built.graph, &skeletons, &mut meshes, &mut warnings);
    }
    let placement = match options.format {
        OutputFormat::Usdz => Placement::Package,
        OutputFormat::Usda if options.copy_textures => Placement::Copy,
        OutputFormat::Usda => Placement::Reference,
    };
    if options.copy_textures && placement == Placement::Package {
        warnings.push("--copy-textures has no effect: .usdz files contain their textures".into());
    }
    // Textures of a referenced file are also looked for around that file.
    let reference_files: Vec<PathBuf> = built
        .graph
        .info
        .references
        .iter()
        .filter_map(|r| r.file.clone())
        .collect();
    let packaged = texture_files::place_textures(
        &mut materials,
        input,
        &reference_files,
        output,
        placement,
        copied,
        &mut warnings,
    )?;
    log::info!(
        "{}: {} transforms, {} meshes, {} materials, {} skeletons, {} m per unit, {} fps, {:?} up",
        input.display(),
        hierarchy.iter().count(),
        meshes.len(),
        materials.len(),
        skeletons.len(),
        units.meters_per_unit,
        units.frames_per_second,
        units.up_axis
    );

    let animation = if options.animation {
        build::anim::bake_animation(&built.graph, &units, options.frame_range, &mut warnings)
    } else {
        Default::default()
    };
    if !animation.frames.is_empty() {
        log::info!(
            "{}: {} animated transforms, frames {} to {}",
            input.display(),
            animation.locals.len(),
            animation.frames[0],
            animation.frames[animation.frames.len() - 1]
        );
    }

    let mut layer = usd::scene_layer(&hierarchy, &meshes, &materials, &skeletons, &animation);
    usd::set_units(&mut layer, &units);
    let replaced = layer.replace_non_finite();
    if replaced > 0 {
        warnings.push(format!(
            "{replaced} values are too large to compute with; 0 is written for them"
        ));
    }
    if let Some(parent) = output.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(|source| Error::Write {
            path: parent.to_path_buf(),
            source,
        })?;
    }
    match options.format {
        OutputFormat::Usda => usd::write_file(output, &layer)?,
        OutputFormat::Usdz => write_package(output, &layer, &packaged)?,
    }
    log::info!("wrote {}", output.display());

    Ok(Report {
        outputs: vec![output.to_path_buf()],
        warnings: warnings
            .into_iter()
            .map(|w| format!("{}: {w}", input.display()))
            .collect(),
    })
}

/// Writes `layer` and the textures it uses to one `.usdz` file (ADR 0023).
fn write_package(output: &Path, layer: &usd::Layer, textures: &[Packaged]) -> Result<()> {
    let stem = output.file_stem().unwrap_or_default().to_string_lossy();
    let mut entries = vec![usd::usdz::Entry {
        name: format!("{stem}.usda"),
        data: usd::to_usda(layer).into_bytes(),
    }];
    for texture in textures {
        let data = std::fs::read(&texture.source).map_err(|source| Error::Io {
            path: texture.source.clone(),
            source,
        })?;
        entries.push(usd::usdz::Entry {
            name: texture.name.clone(),
            data,
        });
    }
    usd::usdz::write_file(output, &entries)
}

/// USD picks the reader by the extension, so `.usdz` files must be packages
/// and packages must be `.usdz` files. Other extensions are refused too: the
/// name is probably a mistake, and the file may be a scene or a texture.
fn check_extension(output: &Path, format: OutputFormat) -> Result<()> {
    let has = |ext: &str| {
        output
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case(ext))
    };
    // `.usd` files can hold text as well.
    if !(has(format.extension()) || format == OutputFormat::Usda && has("usd")) {
        return Err(Error::OutputExtension {
            path: output.to_path_buf(),
            format: format.extension(),
        });
    }
    Ok(())
}

/// Reads a `.ma` or `.mb` scene into the node graph, with the reader's warnings.
fn read_scene(input: &Path, kind: InputKind) -> Result<(scene::Built, Vec<String>)> {
    if kind == InputKind::MayaBinary {
        let doc = mb::read(input).map_err(|e| e.in_file(input))?;
        let mut chunks = 0;
        doc.iff.root.walk(&mut |_, _| chunks += 1);
        log::info!(
            "{}: {chunks} chunks ({:?} bytes wide), Maya {}",
            input.display(),
            doc.iff.width,
            doc.header.maya_version.as_deref().unwrap_or("?")
        );
        return Ok((scene::from_mb(&doc), doc.warnings));
    }
    let doc = ma::read(input).map_err(|e| e.in_file(input))?;
    log::info!(
        "{}: {} commands, encoding {}",
        input.display(),
        doc.statements.len(),
        doc.header.encoding
    );
    Ok((scene::from_ma_file(&doc, input), doc.warnings))
}

/// Where the output of `input` goes: `-o` as given, `<-o folder>/<name>.<format>`
/// when `-o` is an existing folder or ends in a separator, or next to the
/// input.
fn output_path(input: &Path, options: &ConvertOptions) -> PathBuf {
    let ext = options.format.extension();
    let ends_in_separator = |path: &Path| {
        let text = path.to_string_lossy();
        text.ends_with(std::path::is_separator)
    };
    match &options.output {
        Some(dir) if dir.is_dir() || ends_in_separator(dir) => {
            let name = input.file_name().map(PathBuf::from).unwrap_or_default();
            dir.join(name).with_extension(ext)
        }
        Some(path) => path.clone(),
        None => input.with_extension(ext),
    }
}

/// Whether `a` and `b` name the same existing file.
fn same_file(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn output_next_to_the_input_by_default() {
        let options = ConvertOptions::default();
        assert_eq!(
            output_path(Path::new("scenes/a.b.ma"), &options),
            PathBuf::from("scenes/a.b.usda")
        );
    }

    #[test]
    fn output_option_is_a_file_or_an_existing_folder() {
        let file = ConvertOptions {
            output: Some(PathBuf::from("out/x.usda")),
            ..ConvertOptions::default()
        };
        assert_eq!(
            output_path(Path::new("a.ma"), &file),
            PathBuf::from("out/x.usda")
        );
        let folder = ConvertOptions {
            output: Some(PathBuf::from("src")),
            ..ConvertOptions::default()
        };
        assert_eq!(
            output_path(Path::new("scenes/a.ma"), &folder),
            PathBuf::from("src/a.usda")
        );
    }
}
