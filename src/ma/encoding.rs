//! Decodes a `.ma` file to UTF-8 according to its `//Codeset:` header (ADR 0014).
//!
//! Everything after this step works on UTF-8 `str`.

use encoding_rs::Encoding;

/// How many leading lines are searched for the `//Codeset:` header.
const HEADER_LINES: usize = 32;

/// A file decoded to UTF-8.
#[derive(Debug)]
pub struct Decoded {
    pub text: String,
    /// The `//Codeset:` value as written in the file, if any.
    pub codeset: Option<String>,
    /// Name of the encoding actually used, e.g. `Shift_JIS`.
    pub encoding: &'static str,
    pub warnings: Vec<String>,
}

/// Decodes `bytes` using the encoding named by its `//Codeset:` header.
///
/// Without a header the file is read as UTF-8. Invalid byte sequences are
/// replaced with U+FFFD and reported as a warning instead of an error.
pub fn decode(bytes: &[u8]) -> Decoded {
    let mut warnings = Vec::new();
    let codeset = find_codeset(bytes);
    let encoding = match codeset.as_deref() {
        None => encoding_rs::UTF_8,
        Some(label) => encoding_for_codeset(label).unwrap_or_else(|| {
            warnings.push(format!(
                "unknown codeset {label:?}; reading the file as UTF-8"
            ));
            encoding_rs::UTF_8
        }),
    };
    // `decode` also honours a byte order mark, which wins over the header.
    let (text, used, had_errors) = encoding.decode(bytes);
    if had_errors {
        warnings.push(format!(
            "invalid {} byte sequences were replaced with U+FFFD",
            used.name()
        ));
    }
    Decoded {
        text: text.into_owned(),
        codeset,
        encoding: used.name(),
        warnings,
    }
}

/// Returns the value of the `//Codeset:` header line, trimmed.
pub fn find_codeset(bytes: &[u8]) -> Option<String> {
    const PREFIX: &[u8] = b"//Codeset:";
    bytes
        .split(|&b| b == b'\n')
        .take(HEADER_LINES)
        .find_map(|line| line.strip_prefix(PREFIX))
        .map(|value| String::from_utf8_lossy(value).trim().to_string())
}

/// Maps a Maya codeset (a Windows code page number such as `932`, or a label
/// such as `UTF-8` written on Linux and macOS) to an encoding.
pub fn encoding_for_codeset(label: &str) -> Option<&'static Encoding> {
    let Ok(code_page) = label.parse::<u32>() else {
        return Encoding::for_label(label.as_bytes());
    };
    let encoding = match code_page {
        65001 => encoding_rs::UTF_8,
        932 => encoding_rs::SHIFT_JIS,
        20932 | 51932 => encoding_rs::EUC_JP,
        936 => encoding_rs::GBK,
        54936 => encoding_rs::GB18030,
        949 => encoding_rs::EUC_KR,
        950 => encoding_rs::BIG5,
        874 => encoding_rs::WINDOWS_874,
        1250 => encoding_rs::WINDOWS_1250,
        1251 => encoding_rs::WINDOWS_1251,
        // US-ASCII and Latin-1 are subsets of windows-1252.
        1252 | 20127 | 28591 => encoding_rs::WINDOWS_1252,
        1253 => encoding_rs::WINDOWS_1253,
        1254 => encoding_rs::WINDOWS_1254,
        1255 => encoding_rs::WINDOWS_1255,
        1256 => encoding_rs::WINDOWS_1256,
        1257 => encoding_rs::WINDOWS_1257,
        1258 => encoding_rs::WINDOWS_1258,
        _ => return None,
    };
    Some(encoding)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scene(codeset: &str, body: &[u8]) -> Vec<u8> {
        let mut bytes = format!("//Maya ASCII 2026 scene\n//Codeset: {codeset}\n").into_bytes();
        bytes.extend_from_slice(body);
        bytes
    }

    #[test]
    fn finds_codeset_with_crlf() {
        let bytes = b"//Maya ASCII 2026 scene\r\n//Codeset: 932\r\nrequires maya \"2026\";\r\n";
        assert_eq!(find_codeset(bytes).as_deref(), Some("932"));
    }

    #[test]
    fn no_header_means_utf8() {
        let d = decode("fileInfo \"a\" \"é\";".as_bytes());
        assert_eq!(d.encoding, "UTF-8");
        assert_eq!(d.codeset, None);
        assert!(d.text.contains('é'));
        assert!(d.warnings.is_empty());
    }

    #[test]
    fn shift_jis_is_converted_to_utf8() {
        let (sjis, _, _) =
            encoding_rs::SHIFT_JIS.encode("fileInfo \"path\" \"テクスチャ/肌.png\";");
        let d = decode(&scene("932", &sjis));
        assert_eq!(d.encoding, "Shift_JIS");
        assert!(d.text.contains("テクスチャ/肌.png"), "{}", d.text);
        assert!(d.warnings.is_empty());
    }

    #[test]
    fn invalid_bytes_are_replaced_with_a_warning() {
        let d = decode(&scene("65001", b"fileInfo \"a\" \"\xff\";"));
        assert!(d.text.contains('\u{FFFD}'));
        assert_eq!(d.warnings.len(), 1);
    }

    #[test]
    fn unknown_codeset_falls_back_to_utf8_with_a_warning() {
        let d = decode(&scene("99999", b";"));
        assert_eq!(d.encoding, "UTF-8");
        assert_eq!(d.warnings.len(), 1);
    }

    #[test]
    fn codeset_labels_and_numbers() {
        assert_eq!(encoding_for_codeset("UTF-8"), Some(encoding_rs::UTF_8));
        assert_eq!(encoding_for_codeset("65001"), Some(encoding_rs::UTF_8));
        assert_eq!(encoding_for_codeset("932"), Some(encoding_rs::SHIFT_JIS));
        assert_eq!(
            encoding_for_codeset("1252"),
            Some(encoding_rs::WINDOWS_1252)
        );
        assert_eq!(encoding_for_codeset("no-such-codeset"), None);
    }
}
