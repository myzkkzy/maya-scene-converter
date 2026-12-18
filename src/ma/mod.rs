//! `.ma` (Maya ASCII) reader (ADR 0003).
//!
//! bytes --[`encoding`]--> UTF-8 text --[`lexer`]--> statements --[`parser`]--> [`Document`]
//!
//! The result is a list of typed commands in file order;
//! [`crate::scene::from_ma()`] builds the node graph from them.

pub mod command;
pub mod encoding;
pub mod lexer;
pub mod parser;

use std::path::Path;

pub use command::{AttrData, Command, Flag, SetAttr, Statement, Value};

use crate::error::{Error, Result};

/// A parsed `.ma` file.
#[derive(Debug, Clone, PartialEq)]
pub struct Document {
    pub header: Header,
    pub statements: Vec<Statement>,
    /// Skipped commands, unknown flags, decoding problems. Each starts with
    /// `line N:` when it belongs to a line.
    pub warnings: Vec<String>,
}

/// Information from the leading `//` comment lines.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Header {
    /// `2026` from `//Maya ASCII 2026 scene`.
    pub maya_version: Option<String>,
    /// `//Name:`
    pub name: Option<String>,
    /// `//Codeset:` as written.
    pub codeset: Option<String>,
    /// Encoding used to decode the file, e.g. `Shift_JIS`.
    pub encoding: &'static str,
}

/// Reads and parses a `.ma` file.
pub fn read(path: &Path) -> Result<Document> {
    let bytes = std::fs::read(path).map_err(|source| Error::Io {
        path: path.to_path_buf(),
        source,
    })?;
    parse(&bytes)
}

/// Parses the bytes of a `.ma` file.
pub fn parse(bytes: &[u8]) -> Result<Document> {
    let decoded = encoding::decode(bytes);
    let mut warnings = decoded.warnings;
    let mut header = parse_header(&decoded.text);
    header.codeset = decoded.codeset;
    header.encoding = decoded.encoding;
    if header.maya_version.is_none() {
        warnings.push("missing `//Maya ASCII <version> scene` header".into());
    }
    let raw = lexer::statements(&decoded.text)?;
    let statements = parser::parse_statements(raw, &mut warnings)?;
    Ok(Document {
        header,
        statements,
        warnings,
    })
}

fn parse_header(text: &str) -> Header {
    let mut header = Header::default();
    for line in text.lines().take_while(|l| l.starts_with("//")) {
        if let Some(rest) = line.strip_prefix("//Maya ASCII ") {
            header.maya_version = rest.split_whitespace().next().map(str::to_string);
        } else if let Some(name) = line.strip_prefix("//Name:") {
            header.name = Some(name.trim().to_string());
        }
    }
    header
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_header_and_commands() {
        let doc = parse(
            b"//Maya ASCII 2026 scene\r\n//Name: a.ma\r\n//Codeset: 932\r\nrequires maya \"2026\";\r\n",
        )
        .unwrap();
        assert_eq!(doc.header.maya_version.as_deref(), Some("2026"));
        assert_eq!(doc.header.name.as_deref(), Some("a.ma"));
        assert_eq!(doc.header.codeset.as_deref(), Some("932"));
        assert_eq!(doc.header.encoding, "Shift_JIS");
        assert_eq!(doc.statements.len(), 1);
        assert_eq!(doc.statements[0].line, 4);
        assert!(doc.warnings.is_empty(), "{:?}", doc.warnings);
    }

    #[test]
    fn missing_header_is_a_warning() {
        let doc = parse(b"requires maya \"2026\";").unwrap();
        assert_eq!(doc.warnings.len(), 1);
    }

    #[test]
    fn missing_file_is_an_io_error() {
        assert!(matches!(
            read(Path::new("no/such/file.ma")),
            Err(Error::Io { .. })
        ));
    }
}
