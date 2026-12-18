//! Evaluating animation curves (#18, ADR 0021).
//!
//! The expected values come from the formulas of Autodesk's AnimX
//! (<https://github.com/Autodesk/animx>, `src/animx.cpp`): a Hermite cubic
//! between keys for non-weighted curves,
//! `v(u) = ((c0 u + c1) u + m0) u + v0` with
//! `c0 = (dx m0 + dx m1 - 2 dy) / dx^3` and
//! `c1 = (3 dy - 2 dx m0 - dx m1) / dx^2`; a Bezier curve with handles at a
//! third of the tangents for weighted curves; AnimX's `auto` / `autoMix` /
//! `autoEase` slopes and its infinity rules. The slopes of spline, clamped
//! and plateau tangents are our guess (ADR 0021). Maya is not available, so
//! equality with Maya is not checked (docs/testing.md).

use msc::build::anim::{AnimCurve, CurveKind, CurveUnits, read_curve};
use msc::build::units::scene_units;
use msc::{ma, scene};

const TOLERANCE: f64 = 1e-4;

fn curves() -> Vec<(String, AnimCurve)> {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/anim_tangents.ma"
    );
    let doc = ma::parse(&std::fs::read(path).unwrap()).unwrap();
    let built = scene::from_ma(&doc);
    let mut warnings = Vec::new();
    let units = CurveUnits::of_scene(&built.graph, &scene_units(&built.graph, &mut warnings));
    built
        .graph
        .nodes()
        .filter_map(|(_, node)| {
            let kind = CurveKind::of_node_type(&node.node_type)?;
            Some((node.name.clone(), read_curve(node, kind, &units)?))
        })
        .collect()
}

fn curve(name: &str) -> AnimCurve {
    curves()
        .into_iter()
        .find(|(n, _)| n == name)
        .unwrap_or_else(|| panic!("no curve {name}"))
        .1
}

/// The Hermite cubic of a segment from `(0, v0)` to `(dx, v0 + dy)` with
/// the slopes `m0` and `m1`, at `u`.
fn hermite(dx: f64, dy: f64, m0: f64, m1: f64, v0: f64, u: f64) -> f64 {
    let c0 = (dx * m0 + dx * m1 - 2.0 * dy) / dx.powi(3);
    let c1 = (3.0 * dy - 2.0 * dx * m0 - dx * m1) / dx.powi(2);
    ((c0 * u + c1) * u + m0) * u + v0
}

fn check(name: &str, expected: &[(f64, f64)]) {
    let curve = curve(name);
    for &(frame, value) in expected {
        let got = curve.evaluate(frame);
        assert!(
            (got - value).abs() <= TOLERANCE,
            "{name} at frame {frame}: {got}, expected {value}"
        );
    }
}

#[test]
fn keys_are_hit_exactly() {
    let curves = curves();
    assert_eq!(curves.len(), 18);
    for (name, curve) in curves {
        for key in &curve.keys {
            let got = curve.evaluate(key.time);
            assert!(
                (got - key.value).abs() <= TOLERANCE,
                "{name} at its key {}: {got}",
                key.time
            );
        }
    }
}

#[test]
fn linear_tangents() {
    check("linear", &[(5.0, 5.0), (15.0, 5.0), (12.5, 7.5)]);
}

#[test]
fn step_and_step_next() {
    check("step", &[(5.0, 0.0), (9.99, 0.0), (15.0, 10.0)]);
    check("stepNext", &[(0.01, 10.0), (5.0, 10.0), (15.0, 0.0)]);
}

#[test]
fn flat_tangents() {
    check(
        "flat",
        &[(2.5, hermite(10.0, 10.0, 0.0, 0.0, 0.0, 2.5)), (5.0, 5.0)],
    );
}

#[test]
fn spline_tangents() {
    // The slope through the neighbouring keys; towards the only neighbour at
    // the ends.
    check(
        "spline",
        &[
            (5.0, hermite(10.0, 10.0, 1.0, 0.0, 0.0, 5.0)),
            (15.0, hermite(10.0, -10.0, 0.0, -1.0, 10.0, 5.0)),
        ],
    );
}

#[test]
fn clamped_tangents() {
    // The 2nd and 3rd keys have the same value: flat there, no overshoot.
    check(
        "clamped",
        &[
            (5.0, hermite(10.0, 10.0, 1.0, 0.0, 0.0, 5.0)),
            (15.0, 10.0),
            (25.0, hermite(10.0, -10.0, 0.0, -1.0, 10.0, 5.0)),
        ],
    );
}

#[test]
fn auto_tangents() {
    // AnimX `auto`: the spline slope 0.5, limited to 3 * next slope = 0.3;
    // the first and last keys are flat.
    check(
        "auto",
        &[
            (5.0, hermite(10.0, 9.0, 0.0, 0.3, 0.0, 5.0)),
            (15.0, hermite(10.0, 1.0, 0.3, 0.0, 9.0, 5.0)),
        ],
    );
}

#[test]
fn plateau_tangents() {
    // A peak is flat, and so are the ends.
    check(
        "plateau",
        &[
            (2.5, hermite(10.0, 10.0, 0.0, 0.0, 0.0, 2.5)),
            (17.5, hermite(10.0, -10.0, 0.0, 0.0, 10.0, 7.5)),
        ],
    );
}

#[test]
fn auto_mix_and_auto_ease_tangents() {
    let (prev, next) = (0.5, 0.75);
    let f: f64 = 10.0 / 30.0;
    let mix = (1.0 - f) * prev + f * next;
    // AnimX's kEaseCoefficient.
    let c = -0.5;
    let d = f - 0.5;
    let g = 0.5 + d * (1.0 - c + 4.0 * c * d * d);
    let ease = (1.0 - g) * prev + g * next;
    check("autoMix", &[(5.0, hermite(10.0, 5.0, 0.0, mix, 0.0, 5.0))]);
    check(
        "autoEase",
        &[
            (5.0, hermite(10.0, 5.0, 0.0, ease, 0.0, 5.0)),
            (20.0, hermite(20.0, 15.0, ease, 0.0, 5.0, 10.0)),
        ],
    );
}

#[test]
fn fixed_tangents_in_seconds_and_internal_units() {
    // kox 0.5 s = 12 frames and koy 24 cm: slope 2 cm per frame.
    check("fixed", &[(5.0, hermite(10.0, 10.0, 2.0, 0.0, 0.0, 5.0))]);
    // kix 1/24 s = 1 frame and kiy pi/20 rad = 9 degrees: a straight line.
    check("fixedAngle", &[(2.5, 22.5), (5.0, 45.0)]);
}

#[test]
fn weighted_tangents() {
    // Flat weighted tangents as long as the span: the same as Hermite.
    check(
        "weightedFlat",
        &[(2.5, hermite(10.0, 10.0, 0.0, 0.0, 0.0, 2.5)), (5.0, 5.0)],
    );
    // Handles at x = 20 / 3 and 10 - 10 / 3 frames: x(s) = 10 (2 s (1 - s)
    // + s^3) reaches 6.25 at s = 0.5, where y = 5.
    check("weightedLong", &[(6.25, 5.0)]);
}

#[test]
fn infinity() {
    check("cycle", &[(13.0, 3.0), (-7.0, 3.0), (27.0, 7.0)]);
    check(
        "cycleRelative",
        &[(13.0, 13.0), (23.0, 23.0), (-7.0, -7.0), (-13.0, -13.0)],
    );
    check(
        "oscillate",
        &[
            (13.0, 7.0),
            (23.0, 3.0),
            (20.0, 0.0),
            (-3.0, 3.0),
            (-13.0, 7.0),
        ],
    );
    check("linearInfinity", &[(15.0, 15.0), (-5.0, -5.0)]);
    check("flat", &[(-5.0, 0.0), (15.0, 10.0)]);
}
