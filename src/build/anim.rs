//! Evaluating Maya animation curves (`animCurveTL` / `TA` / `TU` / `TT`) at
//! any frame (#18, ADR 0005, ADR 0021).
//!
//! The segment and infinity formulas follow Autodesk's AnimX library
//! (<https://github.com/Autodesk/animx>, Apache-2.0), reimplemented here:
//!
//! - Between two keys the curve is a cubic: a Hermite cubic in time for
//!   non-weighted curves (only the tangent slopes matter), a Bezier curve
//!   with handles at `key ± tangent / 3` for weighted curves (the Bezier
//!   parameter is solved from the time).
//! - A `step` out-tangent holds the previous key's value; `stepnext` jumps to
//!   the next key's value.
//! - Before the first and after the last key, the pre / post infinity
//!   (constant, linear, cycle, cycle with offset, oscillate) applies.
//!
//! Maya saves tangent values (`kix` `kiy` `kox` `koy`) only for some keys;
//! the others are computed from the tangent type. AnimX computes the `auto`
//! family; the formulas for spline, clamped, plateau, linear and flat are
//! not published and are our best guess (ADR 0021), not checked against
//! Maya.
//!
//! Units: key times are frames of the scene's time unit and key values are
//! in the scene's units (degrees for angles when `currentUnit -a degree`), as
//! in `setAttr`. Saved tangents are taken as seconds (x) and Maya's internal
//! units (y: centimeters, radians) and converted (ADR 0021).

use std::collections::{BTreeMap, HashMap};
use std::f64::consts::PI;

use crate::options::{FrameRange, LAST_FRAME, MAX_FRAMES, MAX_POSES};
use crate::scene::attr::{AttrData, is_usable};
use crate::scene::graph::{Node, NodeGraph, NodeId};
use crate::scene::model::{Animation, TransformKind, Units};

use super::dag::{
    TransformAttrs, inverse_scale_source, is_rotation_channel, local_matrix, numbers,
    radians_per_angle_unit, scalar, set_channel, transform_attrs,
};

/// What a curve's values are, for the units of saved tangents.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CurveKind {
    /// `animCurveTL`: lengths.
    Linear,
    /// `animCurveTA`: angles.
    Angular,
    /// `animCurveTU`: plain numbers.
    Unitless,
    /// `animCurveTT`: times.
    Time,
}

impl CurveKind {
    /// The kind of an `animCurveT*` node type.
    pub fn of_node_type(node_type: &str) -> Option<Self> {
        Some(match node_type {
            "animCurveTL" => Self::Linear,
            "animCurveTA" => Self::Angular,
            "animCurveTU" => Self::Unitless,
            "animCurveTT" => Self::Time,
            _ => return None,
        })
    }
}

/// The scene units that saved tangents are converted with.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CurveUnits {
    /// Frames per second of the scene's time unit.
    pub frames_per_second: f64,
    /// Meters per scene length unit.
    pub meters_per_unit: f64,
    /// Whether the scene's angle unit is radians (else degrees).
    pub radians: bool,
}

impl CurveUnits {
    /// The units of `graph`, with `units` from [`super::units::scene_units`].
    pub fn of_scene(graph: &NodeGraph, units: &Units) -> Self {
        Self {
            frames_per_second: units.frames_per_second,
            meters_per_unit: units.meters_per_unit,
            radians: matches!(graph.info.angle_unit.as_deref(), Some("rad" | "radian")),
        }
    }

    /// Scene value units per Maya internal unit of `kind` (centimeters,
    /// radians, seconds).
    fn value_per_internal(&self, kind: CurveKind) -> f64 {
        match kind {
            CurveKind::Linear => 0.01 / self.meters_per_unit,
            CurveKind::Angular if self.radians => 1.0,
            CurveKind::Angular => 180.0 / PI,
            CurveKind::Unitless => 1.0,
            CurveKind::Time => self.frames_per_second,
        }
    }
}

/// Maya's tangent types (`keyTanInType` / `keyTanOutType` values).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TangentType {
    /// 1: the saved tangent.
    Fixed,
    /// 2: towards the neighbouring key.
    Linear,
    /// 3: horizontal.
    Flat,
    /// 5: holds the value until the next key.
    Step,
    /// 17: jumps to the next key's value right after the key.
    StepNext,
    /// 4 and 9, and 6 (slow), 7 (fast) and unknown types.
    Spline,
    /// 10
    Clamped,
    /// 16
    Plateau,
    /// 18, and 29 (auto custom)
    Auto,
    /// 27
    AutoMix,
    /// 28
    AutoEase,
}

impl TangentType {
    pub fn from_maya(value: i64) -> Self {
        match value {
            1 => Self::Fixed,
            2 => Self::Linear,
            3 => Self::Flat,
            5 => Self::Step,
            10 => Self::Clamped,
            16 => Self::Plateau,
            17 => Self::StepNext,
            18 | 29 => Self::Auto,
            27 => Self::AutoMix,
            28 => Self::AutoEase,
            _ => Self::Spline,
        }
    }
}

/// `preInfinity` / `postInfinity`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Infinity {
    /// 0: the first / last key's value.
    Constant,
    /// 1: continues along the first / last key's tangent.
    Linear,
    /// 3: repeats the curve.
    Cycle,
    /// 4: repeats the curve, offset by the change over one cycle.
    CycleRelative,
    /// 5: repeats the curve back and forth.
    Oscillate,
}

impl Infinity {
    pub fn from_maya(value: i64) -> Self {
        match value {
            1 => Self::Linear,
            3 => Self::Cycle,
            4 => Self::CycleRelative,
            5 => Self::Oscillate,
            _ => Self::Constant,
        }
    }
}

/// A tangent as the full handle vector `(x, y)` in frames and values: the
/// Bezier handle sits at a third of it (`key + out / 3`, `key - in / 3`).
/// `x` points forward in time for both sides.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tangent {
    pub kind: TangentType,
    pub x: f64,
    pub y: f64,
}

impl Tangent {
    fn slope(&self) -> f64 {
        if self.x.abs() < 1e-12 {
            0.0
        } else {
            self.y / self.x
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Key {
    /// Frame.
    pub time: f64,
    pub value: f64,
    pub tangent_in: Tangent,
    pub tangent_out: Tangent,
}

/// An animation curve with its tangents resolved.
#[derive(Debug, Clone, PartialEq)]
pub struct AnimCurve {
    /// Sorted by time.
    pub keys: Vec<Key>,
    pub weighted: bool,
    pub pre_infinity: Infinity,
    pub post_infinity: Infinity,
}

/// A key as saved, before its tangents are resolved.
struct SavedKey {
    time: f64,
    value: f64,
    in_type: TangentType,
    out_type: TangentType,
    /// Saved `(kix, kiy)` / `(kox, koy)`, converted to frames and values.
    saved_in: Option<(f64, f64)>,
    saved_out: Option<(f64, f64)>,
}

/// Reads the animCurve node `node` of `kind`. `None` when it has no keys.
pub fn read_curve(node: &Node, kind: CurveKind, units: &CurveUnits) -> Option<AnimCurve> {
    let pairs = indexed(node, ".ktv", 2);
    let default_type =
        scalar(node, "tan").map_or(TangentType::Spline, |v| TangentType::from_maya(v as i64));
    let types = |path: &str| indexed(node, path, 1);
    let (kit, kot) = (types(".kit"), types(".kot"));
    let floats = |path: &str| indexed(node, path, 1);
    let (kix, kiy, kox, koy) = (
        floats(".kix"),
        floats(".kiy"),
        floats(".kox"),
        floats(".koy"),
    );
    let x_scale = units.frames_per_second;
    let y_scale = units.value_per_internal(kind);
    let at = |list: &Elements, i: u32| list.get(&i).map(|v| v[0]);
    let saved =
        |xs: &Elements, ys: &Elements, i: u32| Some((at(xs, i)? * x_scale, at(ys, i)? * y_scale));
    let tangent_type = |list: &Elements, i: u32| {
        at(list, i).map_or(default_type, |v| TangentType::from_maya(v as i64))
    };

    let mut saved_keys: Vec<SavedKey> = pairs
        .iter()
        .map(|(&i, pair)| SavedKey {
            time: pair[0],
            value: pair[1],
            in_type: tangent_type(&kit, i),
            out_type: tangent_type(&kot, i),
            saved_in: saved(&kix, &kiy, i),
            saved_out: saved(&kox, &koy, i),
        })
        .collect();
    if saved_keys.is_empty() {
        return None;
    }
    saved_keys.sort_by(|a, b| a.time.total_cmp(&b.time));

    let keys = (0..saved_keys.len())
        .map(|i| {
            let key = &saved_keys[i];
            Key {
                time: key.time,
                value: key.value,
                tangent_in: resolve(&saved_keys, i, true),
                tangent_out: resolve(&saved_keys, i, false),
            }
        })
        .collect();
    let infinity = |name: &str| {
        scalar(node, name).map_or(Infinity::Constant, |v| Infinity::from_maya(v as i64))
    };
    Some(AnimCurve {
        keys,
        // Maya's default for weightedTangents is on.
        weighted: scalar(node, "wgt").is_none_or(|v| v != 0.0),
        pre_infinity: infinity("pre"),
        post_infinity: infinity("pst"),
    })
}

/// The in- (`is_in`) or out-tangent of `keys[i]`.
fn resolve(keys: &[SavedKey], i: usize, is_in: bool) -> Tangent {
    let key = &keys[i];
    let prev = i.checked_sub(1).map(|p| &keys[p]);
    let next = keys.get(i + 1);
    let kind = if is_in { key.in_type } else { key.out_type };
    // The tangent's length: the span to the neighbour on its side (the
    // handle is a third of it), or the other span at the ends.
    let span = |k: Option<&SavedKey>| k.map(|k| (k.time - key.time).abs());
    let x = if is_in {
        span(prev).or(span(next))
    } else {
        span(next).or(span(prev))
    }
    .filter(|x| *x > 0.0)
    .unwrap_or(1.0);
    let slope_to = |k: &SavedKey| {
        let dx = k.time - key.time;
        if dx == 0.0 {
            0.0
        } else {
            (k.value - key.value) / dx
        }
    };
    let saved = if is_in { key.saved_in } else { key.saved_out };
    let slope = match kind {
        TangentType::Fixed => match saved {
            Some((sx, sy)) => {
                return Tangent { kind, x: sx, y: sy };
            }
            None => spline_slope(key, prev, next),
        },
        TangentType::Flat | TangentType::Step | TangentType::StepNext => 0.0,
        TangentType::Linear => match (is_in, prev, next) {
            (true, Some(p), _) | (false, _, Some(p)) => slope_to(p),
            (_, Some(p), None) | (_, None, Some(p)) => slope_to(p),
            _ => 0.0,
        },
        TangentType::Spline => spline_slope(key, prev, next),
        TangentType::Clamped => {
            let flat_side = |k: Option<&SavedKey>| {
                k.is_some_and(|k| (k.value - key.value).abs() <= 1e-9 * (1.0 + key.value.abs()))
            };
            if flat_side(prev) || flat_side(next) {
                0.0
            } else {
                spline_slope(key, prev, next)
            }
        }
        TangentType::Plateau | TangentType::Auto | TangentType::AutoMix | TangentType::AutoEase => {
            match (prev, next) {
                (Some(p), Some(n)) => auto_slope(kind, key, p, n),
                // The first and last keys are flat.
                _ => 0.0,
            }
        }
    };
    Tangent {
        kind,
        x,
        y: slope * x,
    }
}

/// The slope through the neighbouring keys, or towards the only neighbour.
fn spline_slope(key: &SavedKey, prev: Option<&SavedKey>, next: Option<&SavedKey>) -> f64 {
    let (a, b) = match (prev, next) {
        (Some(p), Some(n)) => ((p.time, p.value), (n.time, n.value)),
        (Some(p), None) => ((p.time, p.value), (key.time, key.value)),
        (None, Some(n)) => ((key.time, key.value), (n.time, n.value)),
        (None, None) => return 0.0,
    };
    if b.0 == a.0 {
        0.0
    } else {
        (b.1 - a.1) / (b.0 - a.0)
    }
}

/// AnimX's `auto`, `autoMix` and `autoEase` slopes, used for plateau too: a
/// target slope, flattened at extremes and limited so that the curve does
/// not overshoot the neighbouring keys.
fn auto_slope(kind: TangentType, key: &SavedKey, prev: &SavedKey, next: &SavedKey) -> f64 {
    let (x, y) = (key.time, key.value);
    let (px, py, nx, ny) = (prev.time, prev.value, next.time, next.value);
    if x == px || nx == x {
        return 0.0;
    }
    let prev_slope = (y - py) / (x - px);
    let next_slope = (ny - y) / (nx - x);
    let f = (x - px) / (nx - px);
    let target = match kind {
        TangentType::AutoMix => (1.0 - f) * prev_slope + f * next_slope,
        TangentType::AutoEase => {
            // AnimX's kEaseCoefficient c = -0.5.
            let c = -0.5;
            let d = f - 0.5;
            let g = 0.5 + d * (1.0 - c + 4.0 * c * d * d);
            (1.0 - g) * prev_slope + g * next_slope
        }
        _ => (ny - py) / (nx - px),
    };
    let sign = |v: f64| if v >= 0.0 { 1.0 } else { -1.0 };
    let (prev3, next3) = (3.0 * prev_slope, 3.0 * next_slope);
    if sign(prev3) != sign(next3) || sign(target) != sign(next3) {
        0.0
    } else if next3 >= 0.0 {
        target.min(next3).min(prev3)
    } else {
        target.max(next3).max(prev3)
    }
}

impl AnimCurve {
    /// The value at `frame`.
    pub fn evaluate(&self, frame: f64) -> f64 {
        let (first, last) = (&self.keys[0], &self.keys[self.keys.len() - 1]);
        if frame < first.time {
            return self.infinity(frame, true);
        }
        if frame > last.time {
            return self.infinity(frame, false);
        }
        // The first key at or after `frame`.
        let n = self.keys.partition_point(|k| k.time < frame);
        let next = &self.keys[n];
        if (next.time - frame).abs() <= 1e-10 || n == 0 {
            return next.value;
        }
        self.segment(&self.keys[n - 1], next, frame)
    }

    fn segment(&self, a: &Key, b: &Key, t: f64) -> f64 {
        match a.tangent_out.kind {
            TangentType::Step => return a.value,
            TangentType::StepNext => return b.value,
            _ => {}
        }
        let dx = b.time - a.time;
        if dx <= 0.0 {
            return b.value;
        }
        if !self.weighted {
            // Hermite with the tangent slopes.
            let (m0, m1) = (a.tangent_out.slope(), b.tangent_in.slope());
            let dy = b.value - a.value;
            let c0 = (dx * m0 + dx * m1 - 2.0 * dy) / (dx * dx * dx);
            let c1 = (3.0 * dy - 2.0 * dx * m0 - dx * m1) / (dx * dx);
            let u = t - a.time;
            return ((c0 * u + c1) * u + m0) * u + a.value;
        }
        // Bezier: handles at a third of the tangents, the x handles kept
        // inside the segment (and the y handles scaled with them) so that
        // time increases along the curve.
        let mut x1 = (a.tangent_out.x / 3.0) / dx;
        let mut x2 = 1.0 - (b.tangent_in.x / 3.0) / dx;
        let mut y1 = a.value + a.tangent_out.y / 3.0;
        let mut y2 = b.value - b.tangent_in.y / 3.0;
        if !(0.0..=1.0).contains(&x1) {
            let clamped = x1.clamp(0.0, 1.0);
            if x1 != 0.0 {
                y1 = a.value + (y1 - a.value) * clamped / x1;
            }
            x1 = clamped;
        }
        if !(0.0..=1.0).contains(&x2) {
            let clamped = x2.clamp(0.0, 1.0);
            if x2 != 1.0 {
                y2 = b.value - (b.value - y2) * (1.0 - clamped) / (1.0 - x2);
            }
            x2 = clamped;
        }
        let s = solve_bezier_x(x1, x2, (t - a.time) / dx);
        bezier(a.value, y1, y2, b.value, s)
    }

    /// The value before the first key (`pre`) or after the last.
    fn infinity(&self, frame: f64, pre: bool) -> f64 {
        let (first, last) = (&self.keys[0], &self.keys[self.keys.len() - 1]);
        let kind = if pre {
            self.pre_infinity
        } else {
            self.post_infinity
        };
        let range = last.time - first.time;
        match kind {
            Infinity::Constant => return if pre { first.value } else { last.value },
            Infinity::Linear => {
                return if pre {
                    first.value - (first.time - frame) * first.tangent_in.slope()
                } else {
                    last.value + (frame - last.time) * last.tangent_out.slope()
                };
            }
            _ if range <= 0.0 => return if pre { first.value } else { last.value },
            _ => {}
        }
        // How far past the end, in whole cycles `k` (1 for the first cycle)
        // and the remainder `r` within the current one.
        let distance = if pre {
            first.time - frame
        } else {
            frame - last.time
        };
        let cycles = (distance / range).floor();
        // Rounding can put it a little outside, where the next call would
        // land here again.
        let r = (distance - cycles * range).clamp(0.0, range);
        let k = cycles + 1.0;
        let mirrored = kind == Infinity::Oscillate && k % 2.0 == 1.0;
        let time = match (pre, mirrored) {
            (true, false) | (false, true) => last.time - r,
            (true, true) | (false, false) => first.time + r,
        };
        let mut value = self.evaluate(time);
        if kind == Infinity::CycleRelative {
            let offset = k * (last.value - first.value);
            value += if pre { -offset } else { offset };
        }
        value
    }
}

/// The cubic Bezier with control values `p0..p3` at parameter `s`.
fn bezier(p0: f64, p1: f64, p2: f64, p3: f64, s: f64) -> f64 {
    let u = 1.0 - s;
    u * u * u * p0 + 3.0 * u * u * s * p1 + 3.0 * u * s * s * p2 + s * s * s * p3
}

/// The parameter where the Bezier with x controls `0, x1, x2, 1` (both in
/// `[0, 1]`, so x never decreases) reaches `x`.
fn solve_bezier_x(x1: f64, x2: f64, x: f64) -> f64 {
    if x <= 0.0 {
        return 0.0;
    }
    if x >= 1.0 {
        return 1.0;
    }
    let (mut lo, mut hi) = (0.0, 1.0);
    let mut s = x;
    for _ in 0..100 {
        let fx = bezier(0.0, x1, x2, 1.0, s) - x;
        if fx.abs() < 1e-14 {
            break;
        }
        if fx > 0.0 {
            hi = s;
        } else {
            lo = s;
        }
        // Newton's step when it stays inside the bracket, else bisection.
        let u = 1.0 - s;
        let d = 3.0 * (u * u * x1 + 2.0 * u * s * (x2 - x1) + s * s * (1.0 - x2));
        let newton = if d > 1e-12 { s - fx / d } else { f64::NAN };
        s = if newton > lo && newton < hi {
            newton
        } else {
            0.5 * (lo + hi)
        };
    }
    s
}

/// Elements of a multi attribute by index.
type Elements = BTreeMap<u32, Vec<f64>>;

/// The elements of the multi attribute `path`, `width` numbers each, by
/// index (`.ktv[0:2]` followed by 6 numbers gives 3 pairs). Elements with
/// numbers that cannot be used (nan, ...) are left out.
fn indexed(node: &Node, path: &str, width: usize) -> Elements {
    let mut out = Elements::new();
    for entry in node.elements(path) {
        let Some(index) = entry.path.last_index() else {
            continue;
        };
        let values = match &entry.data {
            AttrData::Values(_) | AttrData::Tuple { .. } => numbers(&entry.data),
            _ => None,
        };
        let Some(values) = values else {
            continue;
        };
        for (i, chunk) in (index.start()..=index.end()).zip(values.chunks_exact(width)) {
            if chunk.iter().all(|v| is_usable(*v)) {
                out.insert(i, chunk.to_vec());
            }
        }
    }
    out
}

/// Bakes the animation curves that drive transforms and joints, one sample
/// per every whole frame from the start of the range (ADR 0005). The range is
/// `range`, else the scene's playback range ([`playback_range`]), else the
/// keys of those curves, and at most [`MAX_FRAMES`] long. Attributes other than translate, rotate and scale,
/// and curves driving other nodes, are warnings.
pub fn bake_animation(
    graph: &NodeGraph,
    units: &Units,
    range: Option<FrameRange>,
    warnings: &mut Vec<String>,
) -> Animation {
    let curve_units = CurveUnits::of_scene(graph, units);
    let radians = radians_per_angle_unit(graph);
    // Curves by the node and channel they drive, in file order.
    let mut driven: Vec<(NodeId, Vec<(String, AnimCurve)>)> = Vec::new();
    let mut position: HashMap<NodeId, usize> = HashMap::new();
    for connection in graph.connections() {
        let source = graph.node(connection.source.node);
        let Some(kind) = CurveKind::of_node_type(&source.node_type) else {
            continue;
        };
        let target = connection.destination.node;
        let node = graph.node(target);
        let channel = connection.destination.attr.to_string();
        if !matches!(node.node_type.as_str(), "transform" | "joint") {
            warnings.push(format!(
                "{}.{channel} is animated by {}; only transforms and joints are baked",
                node.name, source.name
            ));
            continue;
        }
        if !set_channel(&mut TransformAttrs::default(), &channel, 0.0) {
            warnings.push(format!(
                "{}.{channel} is animated by {}; only translate, rotate and scale are baked",
                node.name, source.name
            ));
            continue;
        }
        let Some(curve) = read_curve(source, kind, &curve_units) else {
            continue;
        };
        let i = *position.entry(target).or_insert_with(|| {
            driven.push((target, Vec::new()));
            driven.len() - 1
        });
        driven[i].1.push((channel, curve));
    }
    if driven.is_empty() {
        return Animation::default();
    }
    // Joints that compensate an animated scale change with it, also without
    // curves of their own.
    let is_scale = |(channel, _): &(String, AnimCurve)| channel.starts_with('s');
    let mut compensated: HashMap<NodeId, usize> = HashMap::new();
    for joint in graph.nodes_of_type("joint") {
        let source = inverse_scale_source(graph, joint).and_then(|s| position.get(&s));
        if let Some(&source) = source.filter(|&&s| driven[s].1.iter().any(is_scale)) {
            compensated.insert(joint, source);
            position.entry(joint).or_insert_with(|| {
                driven.push((joint, Vec::new()));
                driven.len() - 1
            });
        }
    }

    let range = range.or_else(|| playback_range(graph, warnings));
    let (start, end) = match range {
        Some(range) => (range.start, range.end),
        None => driven
            .iter()
            .flat_map(|(_, curves)| curves.iter())
            .flat_map(|(_, curve)| curve.keys.iter().map(|k| k.time))
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), t| {
                (lo.min(t), hi.max(t))
            }),
    };
    // A skeleton is written with all of its joints at every frame.
    let joint = |id: NodeId| graph.node(id).node_type == "joint";
    let others = driven.iter().filter(|(id, _)| !joint(*id)).count();
    let joints = if others < driven.len() {
        graph.nodes_of_type("joint").count()
    } else {
        0
    };
    let (start, end) = limited(start, end, others + joints, warnings);
    let count = ((end - start + 1e-9).floor() as usize) + 1;
    let frames: Vec<f64> = (0..count).map(|i| start + i as f64).collect();

    let bases: Vec<TransformAttrs> = driven
        .iter()
        .map(|(id, _)| transform_attrs(graph, *id, &mut Vec::new()))
        .collect();
    // The attributes of `driven[i]` at a frame.
    let attrs_at = |i: usize, frame: f64| {
        let mut attrs = bases[i];
        for (channel, curve) in &driven[i].1 {
            let mut value = curve.evaluate(frame);
            if is_rotation_channel(channel) {
                value *= radians;
            }
            set_channel(&mut attrs, channel, value);
        }
        attrs
    };
    let locals = driven
        .iter()
        .enumerate()
        .map(|(i, &(id, _))| {
            let kind = graph.node(id).node_type.as_str();
            let kind = if kind == "joint" {
                TransformKind::Joint
            } else {
                TransformKind::Transform
            };
            let matrices = frames
                .iter()
                .map(|&frame| {
                    let mut attrs = attrs_at(i, frame);
                    if let Some(&source) = compensated.get(&id) {
                        attrs.inverse_scale = Some(attrs_at(source, frame).scale);
                    }
                    local_matrix(&attrs, kind)
                })
                .collect();
            (id, matrices)
        })
        .collect();
    Animation { frames, locals }
}

/// The range `start..=end` cut to frames that can be told apart, to
/// [`MAX_FRAMES`] and to [`MAX_POSES`] for `nodes` nodes, with a warning. A key far away from the others or a
/// damaged number would otherwise fill the memory.
fn limited(start: f64, end: f64, nodes: usize, warnings: &mut Vec<String>) -> (f64, f64) {
    let most = MAX_FRAMES.min(MAX_POSES / nodes.max(1)).max(1);
    let first = start.clamp(-LAST_FRAME, LAST_FRAME);
    let last = end
        .clamp(-LAST_FRAME, LAST_FRAME)
        .min(first + (most - 1) as f64);
    // A range with a fraction loses less than a frame here.
    if first != start || last <= end - 1.0 {
        warnings.push(format!(
            "frames {start} to {end} are too many to bake; only {first} to {last} are written \
             (choose others with --frame-range)"
        ));
    }
    (first, last)
}

/// The node in which Maya saves the playback options.
const SCENE_CONFIGURATION: &str = "sceneConfigurationScriptNode";

/// The playback range saved with the scene: `-min` / `-max` of the
/// `playbackOptions` command in `sceneConfigurationScriptNode`. `None` when
/// there is none, with a warning if the node is there but has no range.
pub fn playback_range(graph: &NodeGraph, warnings: &mut Vec<String>) -> Option<FrameRange> {
    let (_, node) = graph
        .nodes()
        .find(|(_, n)| n.name == SCENE_CONFIGURATION && n.node_type == "script")?;
    let script =
        node.attrs
            .iter()
            .rev()
            .find_map(|e| match (&e.data, e.path.segments.as_slice()) {
                (AttrData::String(s), [seg])
                    if matches!(seg.name.as_str(), "b" | "before") && seg.index.is_none() =>
                {
                    Some(s.as_str())
                }
                _ => None,
            })?;
    let range = parse_playback_options(script);
    if range.is_none() {
        warnings.push(format!(
            "{SCENE_CONFIGURATION} has no readable playback range ({script:?}); the keys' range is used"
        ));
    }
    range
}

/// `-min` / `-max` (or `-minTime` / `-maxTime`) of a `playbackOptions`
/// command, e.g. `playbackOptions -min 1 -max 120 -ast 1 -aet 200`.
fn parse_playback_options(script: &str) -> Option<FrameRange> {
    let mut words = script
        .split(|c: char| c.is_whitespace() || c == ';')
        .filter(|w| !w.is_empty());
    words.find(|w| *w == "playbackOptions")?;
    let (mut min, mut max) = (None, None);
    while let Some(word) = words.next() {
        let slot = match word {
            "-min" | "-minTime" => &mut min,
            "-max" | "-maxTime" => &mut max,
            "playbackOptions" => break,
            _ => continue,
        };
        *slot = words.next().and_then(|v| v.parse::<f64>().ok());
    }
    let (start, end) = (min?, max?);
    (start.is_finite() && end.is_finite() && start <= end).then_some(FrameRange { start, end })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_ranges_are_cut() {
        let mut warnings = Vec::new();
        assert_eq!(limited(1.0, 120.5, 1, &mut warnings), (1.0, 120.5));
        assert_eq!(limited(1.0, 1e6, 1, &mut warnings), (1.0, 1e6));
        assert_eq!(warnings, Vec::<String>::new());
        assert_eq!(limited(1.0, 1e300, 1, &mut warnings), (1.0, 1e6));
        assert_eq!(
            limited(-1e300, 0.0, 1, &mut warnings),
            (-1e9, -999_000_001.0)
        );
        assert_eq!(limited(1e300, 1e300, 1, &mut warnings), (1e9, 1e9));
        assert_eq!(limited(1.0, 33_333.0, 300, &mut warnings), (1.0, 33_333.0));
        assert_eq!(warnings.len(), 3);
        assert_eq!(limited(1.0, 1e6, 300, &mut warnings), (1.0, 33_333.0));
        assert_eq!(limited(1.0, 9.0, usize::MAX, &mut warnings), (1.0, 1.0));
        assert_eq!(warnings.len(), 5);
    }

    #[test]
    fn playback_options_are_parsed() {
        let range = |start, end| Some(FrameRange { start, end });
        assert_eq!(
            parse_playback_options("playbackOptions -min 1 -max 120 -ast 1 -aet 200 "),
            range(1.0, 120.0)
        );
        assert_eq!(
            parse_playback_options("playbackOptions -minTime -10 -maxTime 24.5;"),
            range(-10.0, 24.5)
        );
        for script in [
            "",
            "playbackOptions -ast 1 -aet 200",
            "playbackOptions -min 10 -max 1",
            "playbackOptions -min a -max 2",
            "-min 1 -max 2",
        ] {
            assert_eq!(parse_playback_options(script), None, "{script:?}");
        }
    }

    #[test]
    fn bezier_x_is_solved() {
        for &(x1, x2) in &[(1.0 / 3.0, 2.0 / 3.0), (0.0, 1.0), (1.0, 0.0), (0.9, 0.95)] {
            for i in 0..=20 {
                let x = i as f64 / 20.0;
                let s = solve_bezier_x(x1, x2, x);
                assert!(
                    (bezier(0.0, x1, x2, 1.0, s) - x).abs() < 1e-9,
                    "{x1} {x2} {x}"
                );
            }
        }
        // Handles at a third: the parameter is the time.
        assert!((solve_bezier_x(1.0 / 3.0, 2.0 / 3.0, 0.3) - 0.3).abs() < 1e-12);
    }

    #[test]
    fn tangent_type_codes() {
        assert_eq!(TangentType::from_maya(1), TangentType::Fixed);
        assert_eq!(TangentType::from_maya(4), TangentType::Spline);
        assert_eq!(TangentType::from_maya(9), TangentType::Spline);
        assert_eq!(TangentType::from_maya(17), TangentType::StepNext);
        assert_eq!(TangentType::from_maya(28), TangentType::AutoEase);
        assert_eq!(Infinity::from_maya(4), Infinity::CycleRelative);
        assert_eq!(Infinity::from_maya(2), Infinity::Constant);
    }
}
