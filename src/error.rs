//! Library error type.

use std::path::PathBuf;

/// Errors returned by the conversion library.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("input not found: {0}")]
    InputNotFound(PathBuf),

    #[error("unsupported input (expected a .ma file, a .mb file or a folder): {0}")]
    UnsupportedInput(PathBuf),

    #[error("invalid frame range {0:?} (expected START:END with START <= END, e.g. 1:120)")]
    InvalidFrameRange(String),

    #[error("{0} is not implemented yet")]
    NotImplemented(&'static str),
}

pub type Result<T> = std::result::Result<T, Error>;
