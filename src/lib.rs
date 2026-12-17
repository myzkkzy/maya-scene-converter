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
/// Only input validation is implemented so far; the conversion itself
/// arrives with milestone M1 (issue #12).
pub fn convert(input: &Path, options: &ConvertOptions) -> Result<Report> {
    let kind = InputKind::detect(input)?;
    log::debug!(
        "input: {} ({kind:?}), options: {options:?}",
        input.display()
    );
    Err(Error::NotImplemented("conversion"))
}
