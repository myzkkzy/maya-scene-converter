//! Conversion options, independent of the command-line parser.

use std::path::{Path, PathBuf};
use std::str::FromStr;

use crate::error::{Error, Result};

/// What kind of input was given.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputKind {
    /// A Maya ASCII scene (`.ma`).
    MayaAscii,
    /// A Maya binary scene (`.mb`).
    MayaBinary,
    /// A folder of scenes.
    Directory,
}

impl InputKind {
    /// Detects the kind from the file system and the extension (case-insensitive).
    pub fn detect(path: &Path) -> Result<Self> {
        if path.is_dir() {
            return Ok(Self::Directory);
        }
        if !path.is_file() {
            return Err(Error::InputNotFound(path.to_path_buf()));
        }
        Self::from_extension(path).ok_or_else(|| Error::UnsupportedInput(path.to_path_buf()))
    }

    /// Returns the scene kind for a `.ma` / `.mb` path, ignoring the file system.
    pub fn from_extension(path: &Path) -> Option<Self> {
        let ext = path.extension()?.to_str()?;
        if ext.eq_ignore_ascii_case("ma") {
            Some(Self::MayaAscii)
        } else if ext.eq_ignore_ascii_case("mb") {
            Some(Self::MayaBinary)
        } else {
            None
        }
    }
}

/// Output file format.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum OutputFormat {
    /// USD text format.
    #[default]
    Usda,
    /// Zip package of `.usda` and textures.
    Usdz,
}

impl OutputFormat {
    /// File extension without the dot.
    pub fn extension(self) -> &'static str {
        match self {
            Self::Usda => "usda",
            Self::Usdz => "usdz",
        }
    }
}

/// Frames baked at most (4.6 hours at 60 frames per second).
pub const MAX_FRAMES: usize = 1_000_000;

/// Matrices baked at most, one for each node and frame. Each takes about 230
/// bytes until the file is written, so this many need 2.3 GB. It is enough for
/// 300 joints over 9 minutes at 60 frames per second.
pub const MAX_POSES: usize = 10_000_000;

/// Frame numbers go up to this, so that neighbouring frames stay apart.
pub const LAST_FRAME: f64 = 1e9;

/// Inclusive frame range to bake animation over (ADR 0005).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FrameRange {
    pub start: f64,
    pub end: f64,
}

impl FromStr for FrameRange {
    type Err = Error;

    /// Parses `START:END`, e.g. `1:120` or `-10:24.5`.
    fn from_str(s: &str) -> Result<Self> {
        let invalid = || Error::InvalidFrameRange(s.to_string());
        let (start, end) = s.split_once(':').ok_or_else(invalid)?;
        let start: f64 = start.trim().parse().map_err(|_| invalid())?;
        let end: f64 = end.trim().parse().map_err(|_| invalid())?;
        let known = |v: f64| v.abs() <= LAST_FRAME;
        if !known(start) || !known(end) || start > end || end - start >= MAX_FRAMES as f64 {
            return Err(invalid());
        }
        Ok(Self { start, end })
    }
}

/// Options for [`crate::convert`]. Field meanings follow the CLI in docs/architecture.md.
#[derive(Debug, Clone, PartialEq)]
pub struct ConvertOptions {
    /// Output file or folder. `None` writes next to the input.
    pub output: Option<PathBuf>,
    pub format: OutputFormat,
    /// Also convert scenes in subfolders when the input is a folder.
    pub recursive: bool,
    /// `None` uses the scene's playback range.
    pub frame_range: Option<FrameRange>,
    pub animation: bool,
    pub skinning: bool,
    /// Copy textures next to the output and reference them relatively.
    pub copy_textures: bool,
}

impl Default for ConvertOptions {
    fn default() -> Self {
        Self {
            output: None,
            format: OutputFormat::default(),
            recursive: false,
            frame_range: None,
            animation: true,
            skinning: true,
            copy_textures: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_range_parses_integers_negatives_and_decimals() {
        assert_eq!(
            "1:120".parse::<FrameRange>().unwrap(),
            FrameRange {
                start: 1.0,
                end: 120.0
            }
        );
        assert_eq!(
            "-10:24.5".parse::<FrameRange>().unwrap(),
            FrameRange {
                start: -10.0,
                end: 24.5
            }
        );
        assert_eq!(
            " 5 : 5 ".parse::<FrameRange>().unwrap(),
            FrameRange {
                start: 5.0,
                end: 5.0
            }
        );
    }

    #[test]
    fn frame_range_rejects_malformed_or_reversed_input() {
        for s in ["", "1", "1-120", "a:b", "120:1", "1:inf", "NaN:1"] {
            assert!(s.parse::<FrameRange>().is_err(), "{s:?} should be rejected");
        }
    }

    #[test]
    fn input_kind_from_extension_is_case_insensitive() {
        assert_eq!(
            InputKind::from_extension(Path::new("a/scene.ma")),
            Some(InputKind::MayaAscii)
        );
        assert_eq!(
            InputKind::from_extension(Path::new("scene.MB")),
            Some(InputKind::MayaBinary)
        );
        assert_eq!(InputKind::from_extension(Path::new("scene.fbx")), None);
        assert_eq!(InputKind::from_extension(Path::new("scene")), None);
    }

    #[test]
    fn input_kind_detect_reports_missing_input() {
        let err = InputKind::detect(Path::new("does/not/exist.ma")).unwrap_err();
        assert!(matches!(err, Error::InputNotFound(_)));
    }

    #[test]
    fn default_options_keep_animation_and_skinning() {
        let o = ConvertOptions::default();
        assert!(o.animation && o.skinning);
        assert_eq!(o.format.extension(), "usda");
    }
}
