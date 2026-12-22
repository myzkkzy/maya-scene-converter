//! `.usdz` packages (ADR 0002, ADR 0023): a zip file whose entries are not
//! compressed and whose data starts at multiples of 64 bytes, so that
//! readers can map the files in place. The first entry is the layer that is
//! opened.

use std::path::Path;

use crate::error::{Error, Result};

/// Data of every file in the package starts at a multiple of this.
const ALIGNMENT: usize = 64;
/// Id of the extra field used as padding (the one OpenUSD uses).
const PADDING_ID: u16 = 0x1986;
const LOCAL_HEADER_SIZE: usize = 30;
/// Version 1.0: files stored without compression.
const VERSION: u16 = 10;
/// Names are UTF-8.
const FLAGS: u16 = 1 << 11;
/// 1980-01-01, the first date of zip: the same input gives the same bytes.
const DATE: u16 = (1 << 5) | 1;

/// One file of a package.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// Path in the package, with `/`.
    pub name: String,
    pub data: Vec<u8>,
}

/// Writes `entries` to the `.usdz` file at `path`, in order.
pub fn write_file(path: &Path, entries: &[Entry]) -> Result<()> {
    let bytes = to_usdz(entries).ok_or_else(|| Error::PackageTooLarge(path.to_path_buf()))?;
    std::fs::write(path, bytes).map_err(|source| Error::Write {
        path: path.to_path_buf(),
        source,
    })
}

/// The bytes of a package. `None` when they do not fit in a zip file without
/// the zip64 extension (4 GiB, 65535 files), which usdz does not allow.
pub fn to_usdz(entries: &[Entry]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut directory = Vec::new();
    for entry in entries {
        let offset = u32::try_from(out.len()).ok()?;
        let size = u32::try_from(entry.data.len()).ok()?;
        let name_len = u16::try_from(entry.name.len()).ok()?;
        let padding = padding(out.len() + LOCAL_HEADER_SIZE + entry.name.len());

        // The fields shared by the local header and the central directory.
        let mut common = Vec::new();
        for v in [VERSION, FLAGS, 0 /* stored */, 0 /* time */, DATE] {
            common.extend(v.to_le_bytes());
        }
        for v in [crc32(&entry.data), size, size] {
            common.extend(v.to_le_bytes());
        }
        common.extend(name_len.to_le_bytes());

        out.extend(b"PK\x03\x04");
        out.extend(&common);
        out.extend((padding.len() as u16).to_le_bytes());
        out.extend(entry.name.as_bytes());
        out.extend(padding);
        debug_assert_eq!(out.len() % ALIGNMENT, 0);
        out.extend(&entry.data);

        directory.extend(b"PK\x01\x02");
        directory.extend(VERSION.to_le_bytes());
        directory.extend(&common);
        // Extra field, comment, disk, internal (2 bytes each) and external
        // attributes (4 bytes).
        directory.extend([0; 12]);
        directory.extend(offset.to_le_bytes());
        directory.extend(entry.name.as_bytes());
    }
    let count = u16::try_from(entries.len()).ok()?;
    let directory_offset = u32::try_from(out.len()).ok()?;
    let directory_size = u32::try_from(directory.len()).ok()?;
    out.extend(directory);
    out.extend(b"PK\x05\x06");
    out.extend([0; 4]); // Disk numbers.
    out.extend(count.to_le_bytes());
    out.extend(count.to_le_bytes());
    out.extend(directory_size.to_le_bytes());
    out.extend(directory_offset.to_le_bytes());
    out.extend([0; 2]); // No comment.
    u32::try_from(out.len()).ok()?;
    Some(out)
}

/// The extra field that moves data at `offset` to the next multiple of
/// [`ALIGNMENT`]. An extra field is at least 4 bytes long (id and size).
fn padding(offset: usize) -> Vec<u8> {
    let mut len = offset.next_multiple_of(ALIGNMENT) - offset;
    if len == 0 {
        return Vec::new();
    }
    if len < 4 {
        len += ALIGNMENT;
    }
    let mut out = PADDING_ID.to_le_bytes().to_vec();
    out.extend((len as u16 - 4).to_le_bytes());
    out.resize(len, 0);
    out
}

/// CRC-32 as used by zip (reflected, polynomial 0xEDB88320).
fn crc32(data: &[u8]) -> u32 {
    const TABLE: [u32; 256] = {
        let mut table = [0; 256];
        let mut i = 0;
        while i < 256 {
            let mut c = i as u32;
            let mut bit = 0;
            while bit < 8 {
                c = if c & 1 == 1 {
                    0xedb8_8320 ^ (c >> 1)
                } else {
                    c >> 1
                };
                bit += 1;
            }
            table[i] = c;
            i += 1;
        }
        table
    };
    !data.iter().fold(!0, |crc, &b| {
        TABLE[((crc ^ u32::from(b)) & 0xff) as usize] ^ (crc >> 8)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc32_matches_the_check_value() {
        assert_eq!(crc32(b"123456789"), 0xcbf4_3926);
        assert_eq!(crc32(b""), 0);
    }

    #[test]
    fn padding_is_a_valid_extra_field() {
        for offset in 0..200 {
            let p = padding(offset);
            assert_eq!((offset + p.len()) % ALIGNMENT, 0, "{offset}");
            if !p.is_empty() {
                assert_eq!(p[..2], PADDING_ID.to_le_bytes());
                assert_eq!(usize::from(u16::from_le_bytes([p[2], p[3]])), p.len() - 4);
            }
        }
    }

    #[test]
    fn data_is_aligned_for_any_name_length() {
        let entries: Vec<Entry> = (1..=70)
            .map(|n| Entry {
                name: "n".repeat(n),
                data: vec![n as u8; n],
            })
            .collect();
        let bytes = to_usdz(&entries).unwrap();
        let mut at = 0;
        for entry in &entries {
            assert_eq!(&bytes[at..at + 4], b"PK\x03\x04");
            let u16_at = |i: usize| usize::from(u16::from_le_bytes([bytes[i], bytes[i + 1]]));
            assert_eq!(u16_at(at + 26), entry.name.len());
            let data = at + LOCAL_HEADER_SIZE + u16_at(at + 26) + u16_at(at + 28);
            assert_eq!(data % ALIGNMENT, 0);
            assert_eq!(bytes[data..data + entry.data.len()], entry.data);
            at = data + entry.data.len();
        }
        assert_eq!(&bytes[at..at + 4], b"PK\x01\x02");
    }
}
