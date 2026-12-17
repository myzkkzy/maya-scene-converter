//! Warnings and results collected during a conversion.

use std::path::PathBuf;

/// Result of a successful conversion.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Report {
    /// Files written.
    pub outputs: Vec<PathBuf>,
    /// Things that were skipped or approximated; the conversion still succeeded.
    pub warnings: Vec<String>,
}
