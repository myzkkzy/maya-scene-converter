//! `.mb` (Maya binary) reader (ADR 0003, ADR 0012).
//!
//! bytes --[`iff`]--> chunk tree --[`header`]--> [`Document`]
//!
//! [`reader`] turns the chunks into `.ma` commands, from which
//! [`crate::scene::from_mb()`] builds the node graph (#22).

pub mod header;
pub mod iff;
pub mod reader;

use std::path::Path;

pub use header::Header;
pub use iff::{Body, Chunk, GroupKind, Iff, Tag, Width};

use crate::error::{Error, Result};

/// A read `.mb` file: its bytes and their chunk tree.
#[derive(Debug, Clone, PartialEq)]
pub struct Document {
    /// The whole file; data chunks refer to ranges of it.
    pub bytes: Vec<u8>,
    pub iff: Iff,
    pub header: Header,
    /// Chunks that were skipped or not read, by file offset.
    pub warnings: Vec<String>,
}

impl Document {
    /// The bytes of a data chunk of this file.
    pub fn data(&self, chunk: &Chunk) -> &[u8] {
        chunk.data(&self.bytes)
    }
}

/// Reads a `.mb` file.
pub fn read(path: &Path) -> Result<Document> {
    let bytes = std::fs::read(path).map_err(|source| Error::Io {
        path: path.to_path_buf(),
        source,
    })?;
    parse(bytes)
}

/// Reads the bytes of a `.mb` file.
pub fn parse(bytes: Vec<u8>) -> Result<Document> {
    let iff = iff::parse(&bytes)?;
    let mut warnings = iff.warnings.clone();
    let header = match iff.root.find_form(header::HEAD) {
        Some(head) => header::read(head, &bytes, &mut warnings),
        None => {
            warnings.push("the file has no HEAD form (Maya version and units)".into());
            Header::default()
        }
    };
    Ok(Document {
        bytes,
        iff,
        header,
        warnings,
    })
}
