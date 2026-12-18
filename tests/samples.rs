//! Converts every scene in `MSC_SAMPLES_DIR` (docs/testing.md, ADR 0008).
//!
//! The scenes are local and untracked (`samples/`), so this test is ignored by
//! default and never runs in CI:
//!
//! ```powershell
//! $env:MSC_SAMPLES_DIR = "samples"
//! cargo test --test samples -- --ignored --nocapture
//! ```
//!
//! Results are written to `out/` (also untracked). A scene fails the test when
//! the conversion returns an error, except "not implemented yet", which is
//! reported as pending until the corresponding milestone lands.

mod common;

use std::path::Path;

use msc::{ConvertOptions, Error};

enum Outcome {
    Converted { warnings: usize },
    Pending(String),
    Failed(String),
}

#[test]
#[ignore = "needs local scenes: set MSC_SAMPLES_DIR (docs/testing.md)"]
fn convert_all_samples() {
    let Some(samples) = common::samples_dir() else {
        eprintln!(
            "skipped: {} is not set (docs/testing.md)",
            common::SAMPLES_ENV
        );
        return;
    };
    assert!(
        samples.is_dir(),
        "{} is not a folder: {}",
        common::SAMPLES_ENV,
        samples.display()
    );

    let scenes = common::find_scenes(&samples).unwrap();
    assert!(
        !scenes.is_empty(),
        "no .ma / .mb files under {}",
        samples.display()
    );

    let out_root = common::out_dir();
    let mut results = Vec::new();
    for scene in &scenes {
        let options = ConvertOptions {
            output: Some(common::mirrored_output(scene, &samples, &out_root, "usda")),
            ..ConvertOptions::default()
        };
        let outcome = match msc::convert(scene, &options) {
            Ok(report) => Outcome::Converted {
                warnings: report.warnings.len(),
            },
            Err(Error::NotImplemented(what)) => Outcome::Pending(what.to_string()),
            Err(err) => Outcome::Failed(err.to_string()),
        };
        results.push((scene.as_path(), outcome));
    }

    print_summary(&samples, &results);
    let failed = results
        .iter()
        .filter(|(_, o)| matches!(o, Outcome::Failed(_)))
        .count();
    assert_eq!(failed, 0, "{failed} of {} scenes failed", results.len());
}

/// Prints one line per scene, relative to the samples folder. The output stays
/// local; do not paste scene names into issues or PRs (ADR 0008).
fn print_summary(samples: &Path, results: &[(&Path, Outcome)]) {
    let (mut converted, mut pending, mut failed) = (0, 0, 0);
    for (scene, outcome) in results {
        let name = scene.strip_prefix(samples).unwrap_or(scene).display();
        match outcome {
            Outcome::Converted { warnings } => {
                converted += 1;
                println!("ok       {name} ({warnings} warnings)");
            }
            Outcome::Pending(what) => {
                pending += 1;
                println!("pending  {name} ({what} is not implemented yet)");
            }
            Outcome::Failed(err) => {
                failed += 1;
                println!("FAILED   {name}: {err}");
            }
        }
    }
    println!(
        "{} scenes: {converted} converted, {pending} pending, {failed} failed",
        results.len()
    );
}

/// Reads the chunk tree of every `.mb` in `MSC_SAMPLES_DIR` (#21) and builds
/// its node graph (#22): a scene fails when it cannot be read, when chunks
/// had to be skipped, or when the graph does not have one node per `CREA`
/// chunk and one connection per `CWFL` chunk, or has unknown node types.
#[test]
#[ignore = "needs local scenes: set MSC_SAMPLES_DIR (docs/testing.md)"]
fn scan_all_mb_samples() {
    let Some(samples) = common::samples_dir() else {
        eprintln!(
            "skipped: {} is not set (docs/testing.md)",
            common::SAMPLES_ENV
        );
        return;
    };
    let scenes: Vec<_> = common::find_scenes(&samples)
        .unwrap()
        .into_iter()
        .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("mb")))
        .collect();
    let mut failed = 0;
    for scene in &scenes {
        let name = scene.strip_prefix(&samples).unwrap_or(scene).display();
        match msc::mb::read(scene) {
            Ok(doc) => {
                let mut chunks = 0;
                doc.iff.root.walk(&mut |_, _| chunks += 1);
                let h = &doc.header;
                let unit = |u: &Option<String>| u.clone().unwrap_or_else(|| "?".into());
                let status = if doc.warnings.is_empty() {
                    "ok      "
                } else {
                    failed += 1;
                    "SKIPPED "
                };
                println!(
                    "{status} {name}: {:?}, {chunks} chunks, Maya {}, {} / {} / {}",
                    doc.iff.width,
                    unit(&h.maya_version),
                    unit(&h.linear_unit),
                    unit(&h.angle_unit),
                    unit(&h.time_unit),
                );
                for warning in &doc.warnings {
                    println!("           {warning}");
                }
                // The node graph (#22): one node per CREA, one connection per
                // CWFL, and every node type code known.
                let (mut crea, mut cwfl) = (0, 0);
                doc.iff.root.walk(&mut |c, _| match &c.tag.0 {
                    b"CREA" => crea += 1,
                    b"CWFL" => cwfl += 1,
                    _ => {}
                });
                let built = msc::scene::from_mb(&doc);
                let created = built.graph.nodes().filter(|(_, n)| !n.implicit).count();
                let unknown: Vec<&str> = built
                    .graph
                    .nodes()
                    .filter(|(_, n)| n.node_type.starts_with("mb:"))
                    .map(|(_, n)| n.node_type.as_str())
                    .collect();
                let connections = built.graph.connections().len();
                if created != crea || connections != cwfl || !unknown.is_empty() {
                    failed += 1;
                    println!(
                        "GRAPH    {name}: {created} nodes for {crea} CREA, {connections} \
                         connections for {cwfl} CWFL, unknown types {unknown:?}"
                    );
                } else {
                    println!("           {created} nodes, {connections} connections");
                }
            }
            Err(err) => {
                failed += 1;
                println!("FAILED   {name}: {err}");
            }
        }
    }
    println!("{} .mb scenes: {failed} not read as expected", scenes.len());
    assert_eq!(failed, 0, "{failed} of {} .mb scenes", scenes.len());
}
