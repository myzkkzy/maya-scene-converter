//! `msc` command-line interface (docs/architecture.md).

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{ArgAction, Parser, ValueEnum};
use msc::{ConvertOptions, FrameRange, OutputFormat};

/// Convert Maya scenes (.ma / .mb) to USD without Maya.
#[derive(Debug, Parser)]
#[command(name = "msc", version)]
struct Cli {
    /// Scene file (.ma / .mb) or folder of scenes to convert.
    input: PathBuf,

    /// Output file or folder [default: next to the input].
    #[arg(short, long, value_name = "PATH")]
    output: Option<PathBuf>,

    /// Output format.
    #[arg(long, value_enum, default_value_t = Format::Usda)]
    format: Format,

    /// Also convert scenes in subfolders when INPUT is a folder.
    #[arg(long)]
    recursive: bool,

    /// Frames to bake animation over, e.g. 1:120 [default: playback range].
    #[arg(long, value_name = "START:END", allow_hyphen_values = true)]
    frame_range: Option<FrameRange>,

    /// Do not write animation.
    #[arg(long, conflicts_with = "frame_range")]
    no_anim: bool,

    /// Do not write skeletons and skin weights.
    #[arg(long)]
    no_skin: bool,

    /// Copy textures next to the output and reference them relatively.
    #[arg(long)]
    copy_textures: bool,

    /// Show more log output (-v: info, -vv: debug, -vvv: trace).
    #[arg(short, long, action = ArgAction::Count)]
    verbose: u8,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum Format {
    Usda,
    Usdz,
}

impl From<Format> for OutputFormat {
    fn from(f: Format) -> Self {
        match f {
            Format::Usda => OutputFormat::Usda,
            Format::Usdz => OutputFormat::Usdz,
        }
    }
}

impl Cli {
    fn options(&self) -> ConvertOptions {
        ConvertOptions {
            output: self.output.clone(),
            format: self.format.into(),
            recursive: self.recursive,
            frame_range: self.frame_range,
            animation: !self.no_anim,
            skinning: !self.no_skin,
            copy_textures: self.copy_textures,
        }
    }

    fn log_level(&self) -> log::LevelFilter {
        match self.verbose {
            0 => log::LevelFilter::Warn,
            1 => log::LevelFilter::Info,
            2 => log::LevelFilter::Debug,
            _ => log::LevelFilter::Trace,
        }
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    env_logger::Builder::new()
        .filter_level(cli.log_level())
        .parse_env("MSC_LOG")
        .format_timestamp(None)
        .init();

    match run(&cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("error: {err:#}");
            ExitCode::FAILURE
        }
    }
}

fn run(cli: &Cli) -> anyhow::Result<()> {
    let report = msc::convert(&cli.input, &cli.options())?;
    for warning in &report.warnings {
        log::warn!("{warning}");
    }
    for output in &report.outputs {
        println!("{}", output.display());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn cli_definition_is_valid() {
        Cli::command().debug_assert();
    }

    #[test]
    fn defaults_map_to_default_options() {
        let cli = Cli::try_parse_from(["msc", "scene.ma"]).unwrap();
        let expected = ConvertOptions::default();
        assert_eq!(cli.options(), expected);
        assert_eq!(cli.log_level(), log::LevelFilter::Warn);
    }

    #[test]
    fn all_options_map_to_convert_options() {
        let cli = Cli::try_parse_from([
            "msc",
            "scenes",
            "-o",
            "out",
            "--format",
            "usdz",
            "--recursive",
            "--frame-range",
            "-5:120",
            "--no-skin",
            "--copy-textures",
            "-vv",
        ])
        .unwrap();
        let o = cli.options();
        assert_eq!(o.output, Some(PathBuf::from("out")));
        assert_eq!(o.format, OutputFormat::Usdz);
        assert!(o.recursive && o.copy_textures && o.animation && !o.skinning);
        assert_eq!(
            o.frame_range,
            Some(FrameRange {
                start: -5.0,
                end: 120.0
            })
        );
        assert_eq!(cli.log_level(), log::LevelFilter::Debug);
    }

    #[test]
    fn no_anim_conflicts_with_frame_range() {
        let r = Cli::try_parse_from(["msc", "a.ma", "--no-anim", "--frame-range", "1:10"]);
        assert!(r.is_err());
    }

    #[test]
    fn invalid_frame_range_is_rejected() {
        assert!(Cli::try_parse_from(["msc", "a.ma", "--frame-range", "10:1"]).is_err());
    }
}
