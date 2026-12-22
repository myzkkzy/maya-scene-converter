//! Scene units and up axis (#11, ADR 0017).
//!
//! - Length: `currentUnit -l` gives the unit of the values in the file;
//!   it becomes `metersPerUnit`. Values are written as they are.
//! - Time: `currentUnit -t` gives the frame rate; it becomes
//!   `timeCodesPerSecond` and `framesPerSecond`, so one time code is one
//!   Maya frame.
//! - Up axis: Maya does not save it in the scene, but it places the default
//!   `top` camera on the up axis (`0 1000.1 0` with Y up, `0 0 1000.1` with
//!   Z up). The up axis is read from that camera's position. A scene
//!   without that camera is taken as Y up, with a warning.

use glam::DVec3;

use super::dag::vec3;
use crate::scene::graph::NodeGraph;
use crate::scene::model::{Units, UpAxis};

/// The units of `graph`. Unknown unit names are warned about and replaced
/// by Maya's defaults.
pub fn scene_units(graph: &NodeGraph, warnings: &mut Vec<String>) -> Units {
    let defaults = Units::default();
    let info = &graph.info;
    let scene_length = match info.linear_unit.as_deref() {
        None => defaults.meters_per_unit,
        Some(unit) => meters_per_unit(unit).unwrap_or_else(|| {
            warnings.push(format!("unknown linear unit {unit:?}; using centimeters"));
            defaults.meters_per_unit
        }),
    };
    let scene_rate = match info.time_unit.as_deref() {
        None => defaults.frames_per_second,
        Some(unit) => frames_per_second(unit).unwrap_or_else(|| {
            warnings.push(format!("unknown time unit {unit:?}; using film (24 fps)"));
            defaults.frames_per_second
        }),
    };
    // Maya converts the values of a referenced file; this does not.
    for reference in &info.references {
        let other = |unit: &Option<String>, rate: fn(&str) -> Option<f64>, scene: f64| {
            unit.as_deref()
                .and_then(rate)
                .is_some_and(|r| (r - scene).abs() > scene * 1e-6)
        };
        for (what, differs) in [
            (
                "length",
                other(&reference.linear_unit, meters_per_unit, scene_length),
            ),
            (
                "time",
                other(&reference.time_unit, frames_per_second, scene_rate),
            ),
        ] {
            if differs {
                warnings.push(format!(
                    "reference {}: its {what} unit differs from the scene's; values are not \
                     converted",
                    reference.path
                ));
            }
        }
    }
    Units {
        meters_per_unit: scene_length,
        frames_per_second: scene_rate,
        up_axis: up_axis(graph, warnings),
    }
}

/// Meters per unit for a `currentUnit -l` value (long or short name).
pub fn meters_per_unit(unit: &str) -> Option<f64> {
    Some(match unit {
        "millimeter" | "mm" => 0.001,
        "centimeter" | "cm" => 0.01,
        "meter" | "m" => 1.0,
        "kilometer" | "km" => 1000.0,
        "inch" | "in" => 0.0254,
        "foot" | "ft" => 0.3048,
        "yard" | "yd" => 0.9144,
        "mile" | "mi" => 1609.344,
        _ => return None,
    })
}

/// Frames per second for a `currentUnit -t` value: a named unit (`film`,
/// `ntsc`…) or a rate such as `23.976fps` or `29.97df` (drop frame).
pub fn frames_per_second(unit: &str) -> Option<f64> {
    let named = match unit {
        "hour" => Some(1.0 / 3600.0),
        "min" => Some(1.0 / 60.0),
        "sec" => Some(1.0),
        "millisec" => Some(1000.0),
        "game" => Some(15.0),
        "film" => Some(24.0),
        "pal" => Some(25.0),
        "ntsc" => Some(30.0),
        "show" => Some(48.0),
        "palf" => Some(50.0),
        "ntscf" => Some(60.0),
        _ => None,
    };
    named.or_else(|| {
        let rate = unit
            .strip_suffix("fps")
            .or_else(|| unit.strip_suffix("df"))?;
        rate.parse::<f64>()
            .ok()
            .filter(|r| r.is_finite() && *r > 0.0)
    })
}

/// Z when the default `top` camera sits on the Z axis, otherwise Y. A scene
/// without that camera is taken as Y up (Maya's default), with a warning.
fn up_axis(graph: &NodeGraph, warnings: &mut Vec<String>) -> UpAxis {
    let node = graph
        .find("|top")
        .ok()
        .map(|id| graph.node(id))
        .filter(|node| node.node_type == "transform");
    let Some(node) = node else {
        warnings.push("no default \"top\" camera; assuming Y up".into());
        return UpAxis::Y;
    };
    let t = vec3(node, "t", ["tx", "ty", "tz"], DVec3::ZERO);
    if t.z.abs() > t.y.abs() {
        UpAxis::Z
    } else {
        UpAxis::Y
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ma;
    use crate::scene;

    /// The default `top` camera as Maya saves it with Y up.
    const TOP_Y: &str = "createNode transform -s -n \"top\";\n\tsetAttr \".v\" no;\n\tsetAttr \".t\" -type \"double3\" 0 1000.1 0 ;\n\tsetAttr \".r\" -type \"double3\" -90 0 0 ;\ncreateNode camera -s -n \"topShape\" -p \"top\";\n";

    fn units(text: &str) -> (Units, Vec<String>) {
        let built = scene::from_ma(&ma::parse(text.as_bytes()).unwrap());
        assert!(built.warnings.is_empty(), "{:?}", built.warnings);
        let mut warnings = Vec::new();
        (scene_units(&built.graph, &mut warnings), warnings)
    }

    #[test]
    fn maya_defaults_without_current_unit() {
        let (u, warnings) = units("createNode transform -n \"a\";\n");
        assert_eq!(u, Units::default());
        assert_eq!(u.meters_per_unit, 0.01);
        assert_eq!(u.frames_per_second, 24.0);
        assert_eq!(u.up_axis, UpAxis::Y);
        assert_eq!(warnings, vec!["no default \"top\" camera; assuming Y up"]);
    }

    #[test]
    fn linear_units() {
        for (unit, expected) in [
            ("millimeter", 0.001),
            ("mm", 0.001),
            ("centimeter", 0.01),
            ("cm", 0.01),
            ("meter", 1.0),
            ("m", 1.0),
            ("kilometer", 1000.0),
            ("inch", 0.0254),
            ("in", 0.0254),
            ("foot", 0.3048),
            ("ft", 0.3048),
            ("yard", 0.9144),
            ("yd", 0.9144),
            ("mile", 1609.344),
        ] {
            let (u, warnings) = units(&format!("currentUnit -l {unit};\n{TOP_Y}"));
            assert_eq!(u.meters_per_unit, expected, "{unit}");
            assert!(warnings.is_empty());
        }
    }

    #[test]
    fn time_units() {
        for (unit, expected) in [
            ("game", 15.0),
            ("film", 24.0),
            ("pal", 25.0),
            ("ntsc", 30.0),
            ("show", 48.0),
            ("palf", 50.0),
            ("ntscf", 60.0),
            ("sec", 1.0),
            ("millisec", 1000.0),
            ("min", 1.0 / 60.0),
            ("hour", 1.0 / 3600.0),
            ("23.976fps", 23.976),
            ("29.97fps", 29.97),
            ("29.97df", 29.97),
            ("120fps", 120.0),
        ] {
            let (u, warnings) = units(&format!("currentUnit -t {unit};\n{TOP_Y}"));
            assert_eq!(u.frames_per_second, expected, "{unit}");
            assert!(warnings.is_empty());
        }
    }

    #[test]
    fn unknown_units_fall_back_with_warnings() {
        let (u, warnings) = units(&format!("currentUnit -l parsec -t fortnight;\n{TOP_Y}"));
        assert_eq!(u.meters_per_unit, 0.01);
        assert_eq!(u.frames_per_second, 24.0);
        assert_eq!(
            warnings,
            vec![
                "unknown linear unit \"parsec\"; using centimeters",
                "unknown time unit \"fortnight\"; using film (24 fps)",
            ]
        );
        assert_eq!(frames_per_second("0fps"), None);
        assert_eq!(frames_per_second("fps"), None);
    }

    /// The default cameras as Maya saves them with Y up and with Z up.
    #[test]
    fn up_axis_from_the_top_camera() {
        assert_eq!(units(TOP_Y), (Units::default(), vec![]));

        let z_up = "createNode transform -s -n \"top\";\n\tsetAttr \".v\" no;\n\tsetAttr \".t\" -type \"double3\" 0 0 1000.1 ;\ncreateNode camera -s -n \"topShape\" -p \"top\";\n";
        let (u, warnings) = units(z_up);
        assert_eq!((u.up_axis, warnings.len()), (UpAxis::Z, 0));

        // Only the root `top` counts, not a node of that name elsewhere.
        let nested = "createNode transform -n \"rig\";\ncreateNode transform -n \"top\" -p \"rig\";\n\tsetAttr \".t\" -type \"double3\" 0 0 5 ;\n";
        let (u, warnings) = units(nested);
        assert_eq!(u.up_axis, UpAxis::Y);
        assert_eq!(warnings, vec!["no default \"top\" camera; assuming Y up"]);
    }
}
