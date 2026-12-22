//! Library error type.

use std::path::PathBuf;

/// Errors returned by the conversion library.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("input not found: {0}")]
    InputNotFound(PathBuf),

    #[error("unsupported input (expected a .ma file, a .mb file or a folder): {0}")]
    UnsupportedInput(PathBuf),

    #[error(
        "invalid frame range {0:?} (expected START:END with START <= END, e.g. 1:120, \
         and at most {max} frames)",
        max = crate::options::MAX_FRAMES
    )]
    InvalidFrameRange(String),

    #[error("cannot read {path}: {source}")]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },

    #[error("cannot write {path}: {source}")]
    Write {
        path: PathBuf,
        source: std::io::Error,
    },

    /// A scene file could not be parsed. `line` is 1-based.
    #[error("line {line}: {message}")]
    Parse { line: u32, message: String },

    /// A binary scene could not be parsed. `offset` is in bytes from the start.
    #[error("offset {offset:#x}: {message}")]
    Binary { offset: u64, message: String },

    /// A parse error annotated with the file it came from. The inner error is
    /// part of the message (not a `source`), so it is printed once.
    #[error("{path}: {error}")]
    InFile { path: PathBuf, error: Box<Error> },

    #[error("the output would overwrite the input: {0}")]
    OutputIsInput(PathBuf),

    #[error(
        "{path}: the file name must end in .{format} with --format {format} \
         (for a new folder, end the path in /)"
    )]
    OutputExtension { path: PathBuf, format: &'static str },

    #[error("{0}: too large for a .usdz file (4 GiB, 65535 files)")]
    PackageTooLarge(PathBuf),

    #[error("the input is a folder: {0}")]
    InputIsFolder(PathBuf),

    #[error("the input is a folder, so the output must be a folder too: {0}")]
    OutputNotFolder(PathBuf),

    #[error("no .ma or .mb files in {path}{hint}")]
    NoScenes { path: PathBuf, hint: &'static str },

    #[error("{0}: internal error (this is a bug in msc)")]
    Internal(PathBuf),
}

impl Error {
    /// Adds the file path to a parse error.
    pub fn in_file(self, path: impl Into<PathBuf>) -> Self {
        match self {
            Self::Parse { .. } | Self::Binary { .. } => Self::InFile {
                path: path.into(),
                error: Box::new(self),
            },
            other => other,
        }
    }
}

/// `text` for a message, cut when it is long (a damaged file can have a
/// "word" of any length).
pub(crate) fn excerpt(text: &str) -> String {
    const MAX: usize = 60;
    match text.char_indices().nth(MAX) {
        Some((end, _)) => format!("{}...", &text[..end]),
        None => text.to_string(),
    }
}

pub type Result<T> = std::result::Result<T, Error>;
