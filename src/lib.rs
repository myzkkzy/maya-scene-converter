//! Convert Maya scenes (.ma / .mb) to USD without Maya.
//!
//! Data flow (docs/architecture.md):
//! `.ma` / `.mb` -> [`scene`] node graph -> [`build`] model -> [`usd`] writer.

pub mod build;
pub mod error;
pub mod ma;
pub mod mb;
pub mod options;
pub mod report;
pub mod scene;
pub mod usd;

pub use error::{Error, Result};
pub use options::{ConvertOptions, FrameRange, InputKind, OutputFormat};
pub use report::Report;

use std::path::Path;

/// Converts the scene (or the folder of scenes) at `input` to USD.
///
/// So far a `.ma` input is parsed (so parse errors are reported), but nothing
/// is written yet: the conversion arrives with milestone M1 (issue #12).
pub fn convert(input: &Path, options: &ConvertOptions) -> Result<Report> {
    let kind = InputKind::detect(input)?;
    log::debug!(
        "input: {} ({kind:?}), options: {options:?}",
        input.display()
    );
    match kind {
        InputKind::MayaAscii => {
            let doc = ma::read(input).map_err(|e| e.in_file(input))?;
            log::info!(
                "{}: {} commands, encoding {}",
                input.display(),
                doc.statements.len(),
                doc.header.encoding
            );
            let built = scene::from_ma(&doc);
            log::info!(
                "{}: {} nodes, {} connections",
                input.display(),
                built.graph.len(),
                built.graph.connections().len()
            );
            let mut warnings = built.warnings.clone();
            let hierarchy = build::dag::build_hierarchy(&built.graph, &mut warnings);
            let meshes = build::mesh::build_meshes(&built.graph, &mut warnings);
            let units = build::units::scene_units(&built.graph, &mut warnings);
            log::info!(
                "{}: {} transforms, {} meshes, {} m per unit, {} fps, {:?} up",
                input.display(),
                hierarchy.iter().count(),
                meshes.len(),
                units.meters_per_unit,
                units.frames_per_second,
                units.up_axis
            );
            for warning in doc.warnings.iter().chain(&warnings) {
                log::warn!("{}: {warning}", input.display());
            }
            Err(Error::NotImplemented("conversion"))
        }
        InputKind::MayaBinary => Err(Error::NotImplemented(".mb input")),
        InputKind::Directory => Err(Error::NotImplemented("folder input")),
    }
}
