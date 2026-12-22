//! The transform hierarchy and its matrices (#9).
//!
//! Local matrices follow Maya's documented order (Autodesk Maya API
//! reference, `MTransformationMatrix` and the `transform` / `joint` node
//! documentation). Maya writes them for row vectors (`p' = p * M`):
//!
//! ```text
//! transform: M = SP^-1 * S * SH * SP * ST * RP^-1 * RA * R * RP * RT * T
//! joint:     M = S * RA * R * JO * IS * T
//! ```
//!
//! - `S` scale `s`, `SH` shear `sh`, `SP` / `ST` scale pivot `sp` and its
//!   translation `spt`, `RP` / `RT` rotate pivot `rp` and its translation
//!   `rpt`, `RA` rotate axis `ra`, `R` rotate `r` in the order `ro`, `T`
//!   translate `t`
//! - `JO` joint orient `jo`; `IS` the inverse of the parent joint's scale
//!   (`segmentScaleCompensate`, through the `is` input)
//! - `RA` and `JO` are always applied in XYZ order
//!
//! glam uses column vectors, so the code multiplies the same matrices in the
//! reverse order.

use std::collections::HashSet;

use glam::{DMat3, DMat4, DVec3};

use crate::scene::attr::{AttrData, AttrPath};
use crate::scene::graph::{Node, NodeGraph, NodeId};
use crate::scene::model::{Hierarchy, Transform, TransformKind};

/// Rotation order (`ro`): the axes in the order they are applied.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum RotateOrder {
    #[default]
    Xyz,
    Yzx,
    Zxy,
    Xzy,
    Yxz,
    Zyx,
}

impl RotateOrder {
    /// Maya's enum value of `ro` (0 = xyz ... 5 = zyx).
    pub fn from_maya(value: i64) -> Option<Self> {
        Some(match value {
            0 => Self::Xyz,
            1 => Self::Yzx,
            2 => Self::Zxy,
            3 => Self::Xzy,
            4 => Self::Yxz,
            5 => Self::Zyx,
            _ => return None,
        })
    }

    /// Axis indices (0 = X) in the order they are applied.
    fn axes(self) -> [usize; 3] {
        match self {
            Self::Xyz => [0, 1, 2],
            Self::Yzx => [1, 2, 0],
            Self::Zxy => [2, 0, 1],
            Self::Xzy => [0, 2, 1],
            Self::Yxz => [1, 0, 2],
            Self::Zyx => [2, 1, 0],
        }
    }
}

/// The transform attributes that make up a local matrix. Angles are in
/// radians; lengths in scene units.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TransformAttrs {
    pub translate: DVec3,
    pub rotate: DVec3,
    pub rotate_order: RotateOrder,
    pub scale: DVec3,
    /// `(xy, xz, yz)`
    pub shear: DVec3,
    pub rotate_pivot: DVec3,
    pub rotate_pivot_translate: DVec3,
    pub scale_pivot: DVec3,
    pub scale_pivot_translate: DVec3,
    pub rotate_axis: DVec3,
    /// Joints only.
    pub joint_orient: DVec3,
    /// Joints only: the parent joint's scale to compensate, if any.
    pub inverse_scale: Option<DVec3>,
}

impl Default for TransformAttrs {
    fn default() -> Self {
        Self {
            translate: DVec3::ZERO,
            rotate: DVec3::ZERO,
            rotate_order: RotateOrder::Xyz,
            scale: DVec3::ONE,
            shear: DVec3::ZERO,
            rotate_pivot: DVec3::ZERO,
            rotate_pivot_translate: DVec3::ZERO,
            scale_pivot: DVec3::ZERO,
            scale_pivot_translate: DVec3::ZERO,
            rotate_axis: DVec3::ZERO,
            joint_orient: DVec3::ZERO,
            inverse_scale: None,
        }
    }
}

/// `R` for `angles` (radians) applied in `order`.
pub fn rotation(angles: DVec3, order: RotateOrder) -> DMat4 {
    let axis = |i: usize| match i {
        0 => DMat4::from_rotation_x(angles.x),
        1 => DMat4::from_rotation_y(angles.y),
        _ => DMat4::from_rotation_z(angles.z),
    };
    let [a, b, c] = order.axes();
    // Column vectors: the first rotation is the rightmost factor.
    axis(c) * axis(b) * axis(a)
}

fn shear(sh: DVec3) -> DMat4 {
    // Maya's row-vector SH has xy, xz, yz below the diagonal; transposed for
    // column vectors.
    DMat4::from_mat3(DMat3::from_cols(
        DVec3::new(1.0, 0.0, 0.0),
        DVec3::new(sh.x, 1.0, 0.0),
        DVec3::new(sh.y, sh.z, 1.0),
    ))
}

/// The local matrix of a `transform` node.
pub fn transform_matrix(a: &TransformAttrs) -> DMat4 {
    let t = DMat4::from_translation;
    t(a.translate)
        * t(a.rotate_pivot_translate)
        * t(a.rotate_pivot)
        * rotation(a.rotate, a.rotate_order)
        * rotation(a.rotate_axis, RotateOrder::Xyz)
        * t(-a.rotate_pivot)
        * t(a.scale_pivot_translate)
        * t(a.scale_pivot)
        * shear(a.shear)
        * DMat4::from_scale(a.scale)
        * t(-a.scale_pivot)
}

/// The local matrix of a `joint` node.
pub fn joint_matrix(a: &TransformAttrs) -> DMat4 {
    // Nothing compensates a scale of 0.
    let inverse = |s: f64| if s == 0.0 { 1.0 } else { s.recip() };
    let inverse_scale = a.inverse_scale.map_or(DMat4::IDENTITY, |s| {
        DMat4::from_scale(DVec3::new(inverse(s.x), inverse(s.y), inverse(s.z)))
    });
    DMat4::from_translation(a.translate)
        * inverse_scale
        * rotation(a.joint_orient, RotateOrder::Xyz)
        * rotation(a.rotate, a.rotate_order)
        * rotation(a.rotate_axis, RotateOrder::Xyz)
        * DMat4::from_scale(a.scale)
}

/// The inverse of `m`, or `None` when it has none (a scale of 0, for example).
pub(crate) fn inverse(m: &DMat4) -> Option<DMat4> {
    Some(m.inverse()).filter(DMat4::is_finite)
}

/// The local matrix for `a` of a transform (or joint, `kind`).
pub fn local_matrix(a: &TransformAttrs, kind: TransformKind) -> DMat4 {
    match kind {
        TransformKind::Joint => joint_matrix(a),
        TransformKind::Transform => transform_matrix(a),
    }
}

/// The attributes of the transform or joint `id`, as [`build_hierarchy`]
/// reads them. Problems go to `warnings`.
pub fn transform_attrs(
    graph: &NodeGraph,
    id: NodeId,
    warnings: &mut Vec<String>,
) -> TransformAttrs {
    let mut ignored = Vec::new();
    let mut b = HierarchyBuilder {
        graph,
        angle: angle_factor(graph.info.angle_unit.as_deref(), &mut ignored),
        warnings,
        seen: HashSet::new(),
        repeats: 0,
        left_out: None,
    };
    let node = graph.node(id);
    b.attrs(id, &node.name, transform_kind(node))
}

/// Radians per angle unit of `graph` (degrees unless `currentUnit -a` says
/// otherwise).
pub fn radians_per_angle_unit(graph: &NodeGraph) -> f64 {
    angle_factor(graph.info.angle_unit.as_deref(), &mut Vec::new())
}

fn transform_kind(node: &Node) -> TransformKind {
    if node.node_type == "joint" {
        TransformKind::Joint
    } else {
        TransformKind::Transform
    }
}

/// Sets the channel `name` (`tx` or `translateX`, `rx`, `sx`, ...) of `a`
/// to `value`, an angle in radians for rotations. `false` for other
/// attributes.
pub fn set_channel(a: &mut TransformAttrs, name: &str, value: f64) -> bool {
    let (vector, axis) = match name {
        "tx" | "translateX" => (&mut a.translate, 0),
        "ty" | "translateY" => (&mut a.translate, 1),
        "tz" | "translateZ" => (&mut a.translate, 2),
        "rx" | "rotateX" => (&mut a.rotate, 0),
        "ry" | "rotateY" => (&mut a.rotate, 1),
        "rz" | "rotateZ" => (&mut a.rotate, 2),
        "sx" | "scaleX" => (&mut a.scale, 0),
        "sy" | "scaleY" => (&mut a.scale, 1),
        "sz" | "scaleZ" => (&mut a.scale, 2),
        _ => return false,
    };
    vector[axis] = value;
    true
}

/// Whether the channel `name` is a rotation (its value is an angle).
pub fn is_rotation_channel(name: &str) -> bool {
    matches!(name, "rx" | "ry" | "rz" | "rotateX" | "rotateY" | "rotateZ")
}

/// Transforms nest at most this deep. Rigs stay far below it, and the code
/// that walks the tree (here and in USD readers) uses the stack.
pub const MAX_DEPTH: usize = 1000;

/// Transforms written again for instances at most. Instances of instances
/// multiply: 30 levels of two would give a billion.
const MAX_REPEATS: usize = 100_000;

/// Builds the transform hierarchy of `graph`. Problems (unknown rotate
/// orders, too many levels, ...) are added to `warnings`.
pub fn build_hierarchy(graph: &NodeGraph, warnings: &mut Vec<String>) -> Hierarchy {
    let mut b = HierarchyBuilder {
        graph,
        angle: angle_factor(graph.info.angle_unit.as_deref(), warnings),
        warnings,
        seen: HashSet::new(),
        repeats: 0,
        left_out: None,
    };
    let roots = graph
        .roots()
        .filter(|&id| is_transform(graph, id))
        .filter_map(|id| b.build(id, "", DMat4::IDENTITY, 0))
        .collect();
    if let Some((path, why, count)) = b.left_out {
        warnings.push(format!(
            "{path}: {why}; left out with everything below it ({count} such nodes)"
        ));
    }
    Hierarchy { roots }
}

/// Radians per scene angle unit.
fn angle_factor(unit: Option<&str>, warnings: &mut Vec<String>) -> f64 {
    match unit {
        None | Some("degree" | "deg") => 1f64.to_radians(),
        Some("radian" | "rad") => 1.0,
        Some(other) => {
            warnings.push(format!("unknown angle unit {other:?}; using degrees"));
            1f64.to_radians()
        }
    }
}

/// Transforms and joints, and any other DAG node with children (transform
/// subtypes such as `lodGroup`).
fn is_transform(graph: &NodeGraph, id: NodeId) -> bool {
    let node = graph.node(id);
    matches!(node.node_type.as_str(), "transform" | "joint") || !node.children.is_empty()
}

struct HierarchyBuilder<'a> {
    graph: &'a NodeGraph,
    /// Radians per scene angle unit.
    angle: f64,
    warnings: &'a mut Vec<String>,
    /// Nodes built so far.
    seen: HashSet<NodeId>,
    /// Nodes built again for an instance.
    repeats: usize,
    /// The first node left out, why, and how many were.
    left_out: Option<(String, String, usize)>,
}

impl HierarchyBuilder<'_> {
    fn build(
        &mut self,
        id: NodeId,
        parent_path: &str,
        parent_world: DMat4,
        depth: usize,
    ) -> Option<Transform> {
        let node = self.graph.node(id);
        let path = format!("{parent_path}|{}", node.name);
        self.repeats += usize::from(!self.seen.insert(id));
        let why = if depth >= MAX_DEPTH {
            Some(format!("more than {MAX_DEPTH} levels of transforms"))
        } else if self.repeats > MAX_REPEATS {
            Some(format!("more than {MAX_REPEATS} instanced transforms"))
        } else {
            None
        };
        if let Some(why) = why {
            self.left_out.get_or_insert((path, why, 0)).2 += 1;
            return None;
        }
        let kind = transform_kind(node);
        let attrs = self.attrs(id, &path, kind);
        let local = local_matrix(&attrs, kind);
        let inherits = scalar(node, "it").is_none_or(|v| v != 0.0);
        let world = if inherits {
            parent_world * local
        } else {
            local
        };

        let mut children = Vec::new();
        let mut shapes = Vec::new();
        for &child in &node.children {
            if is_transform(self.graph, child) {
                children.extend(self.build(child, &path, world, depth + 1));
            } else {
                shapes.push(child);
            }
        }

        Some(Transform {
            node: id,
            name: node.name.clone(),
            path,
            kind,
            local,
            world,
            visible: scalar(node, "v").is_none_or(|v| v != 0.0),
            inherits_transform: inherits,
            children,
            shapes,
        })
    }

    fn attrs(&mut self, id: NodeId, path: &str, kind: TransformKind) -> TransformAttrs {
        let node = self.graph.node(id);
        let d = TransformAttrs::default();
        let v = |name, children, default| vec3(node, name, children, default);
        let rotate_order = match scalar(node, "ro") {
            None => RotateOrder::Xyz,
            Some(value) => RotateOrder::from_maya(value as i64).unwrap_or_else(|| {
                self.warnings
                    .push(format!("{path}: unknown rotate order {value}; using xyz"));
                RotateOrder::Xyz
            }),
        };
        let mut attrs = TransformAttrs {
            translate: v("t", ["tx", "ty", "tz"], d.translate),
            rotate: v("r", ["rx", "ry", "rz"], d.rotate) * self.angle,
            rotate_order,
            scale: v("s", ["sx", "sy", "sz"], d.scale),
            shear: v("sh", ["shxy", "shxz", "shyz"], d.shear),
            rotate_pivot: v("rp", ["rpx", "rpy", "rpz"], d.rotate_pivot),
            rotate_pivot_translate: v("rpt", ["rptx", "rpty", "rptz"], d.rotate_pivot_translate),
            scale_pivot: v("sp", ["spx", "spy", "spz"], d.scale_pivot),
            scale_pivot_translate: v("spt", ["sptx", "spty", "sptz"], d.scale_pivot_translate),
            rotate_axis: v("ra", ["rax", "ray", "raz"], d.rotate_axis) * self.angle,
            ..d
        };
        if kind == TransformKind::Joint {
            attrs.joint_orient = v("jo", ["jox", "joy", "joz"], d.joint_orient) * self.angle;
            attrs.inverse_scale = self.inverse_scale(id);
        }
        attrs
    }

    fn inverse_scale(&self, id: NodeId) -> Option<DVec3> {
        let source = self.graph.node(inverse_scale_source(self.graph, id)?);
        Some(vec3(source, "s", ["sx", "sy", "sz"], DVec3::ONE))
    }
}

/// The joint whose scale the joint `id` compensates: the one connected to its
/// `is` (`inverseScale`) input, when `segmentScaleCompensate` is on (the
/// default).
pub(crate) fn inverse_scale_source(graph: &NodeGraph, id: NodeId) -> Option<NodeId> {
    if scalar(graph.node(id), "ssc").is_some_and(|v| v == 0.0) {
        return None;
    }
    let is = AttrPath::parse("is").expect("valid path");
    let connection = graph.inputs(id, &is).next()?;
    (connection.source.attr.to_string() == "s").then_some(connection.source.node)
}

/// The numbers in a `setAttr` value, if all of it is numbers.
pub(crate) fn numbers(data: &AttrData) -> Option<Vec<f64>> {
    match data {
        AttrData::Tuple { values, .. } => Some(values.clone()),
        AttrData::Values(values) => values.iter().map(|v| v.as_f64()).collect(),
        _ => None,
    }
}

/// The last single number set on the plain attribute `name`.
pub(crate) fn scalar(node: &Node, name: &str) -> Option<f64> {
    node.attrs
        .iter()
        .rev()
        .filter(|e| is_plain(&e.path, name))
        .find_map(|e| numbers(&e.data).and_then(|v| v.first().copied()))
}

/// A 3-component attribute, applying `setAttr`s of the compound (`.t`) and
/// of its children (`.tx`) in file order.
pub(crate) fn vec3(node: &Node, compound: &str, children: [&str; 3], default: DVec3) -> DVec3 {
    let mut value = default;
    for entry in &node.attrs {
        let Some(numbers) = numbers(&entry.data) else {
            continue;
        };
        if is_plain(&entry.path, compound) {
            if let [x, y, z, ..] = numbers[..] {
                value = DVec3::new(x, y, z);
            }
        } else if let Some(i) = children.iter().position(|c| is_plain(&entry.path, c)) {
            if let Some(&x) = numbers.first() {
                value[i] = x;
            }
        }
    }
    value
}

/// Whether `path` is the single, unindexed attribute `name`.
fn is_plain(path: &AttrPath, name: &str) -> bool {
    matches!(path.segments.as_slice(), [s] if s.name == name && s.index.is_none())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ma;
    use crate::scene;

    const EPS: f64 = 1e-12;

    fn deg(x: f64, y: f64, z: f64) -> DVec3 {
        DVec3::new(x, y, z) * 1f64.to_radians()
    }

    fn assert_point(m: &DMat4, p: DVec3, expected: DVec3) {
        let got = m.transform_point3(p);
        assert!(
            got.abs_diff_eq(expected, EPS),
            "{p} -> {got}, expected {expected}"
        );
    }

    fn assert_matrix(got: &DMat4, expected: &DMat4) {
        assert!(got.abs_diff_eq(*expected, EPS), "{got}\n!=\n{expected}");
    }

    #[test]
    fn identity_by_default() {
        assert_matrix(
            &transform_matrix(&TransformAttrs::default()),
            &DMat4::IDENTITY,
        );
        assert_matrix(&joint_matrix(&TransformAttrs::default()), &DMat4::IDENTITY);
    }

    #[test]
    fn rotate_orders() {
        // r = (90, 90, 0). With xyz, X turns +Y into +Z, then Y turns +Z into
        // +X. With zyx, Y leaves +Y alone, then X turns it into +Z.
        let r = deg(90.0, 90.0, 0.0);
        let y = DVec3::Y;
        assert_point(&rotation(r, RotateOrder::Xyz), y, DVec3::X);
        assert_point(&rotation(r, RotateOrder::Zyx), y, DVec3::Z);
        // yzx: Y (+Y stays), Z (0), X: +Y -> +Z.
        assert_point(&rotation(r, RotateOrder::Yzx), y, DVec3::Z);
        // yxz: Y (+Y stays), X: +Y -> +Z, Z (0).
        assert_point(&rotation(r, RotateOrder::Yxz), y, DVec3::Z);
        // xzy: X: +Y -> +Z, Z (0), Y: +Z -> +X.
        assert_point(&rotation(r, RotateOrder::Xzy), y, DVec3::X);
        // zxy: Z (0), X: +Y -> +Z, Y: +Z -> +X.
        assert_point(&rotation(r, RotateOrder::Zxy), y, DVec3::X);

        // r = (0, 90, 90) on +X: xyz -> Y turns +X into -Z, Z leaves -Z;
        // zyx -> Z turns +X into +Y, Y leaves +Y.
        let r = deg(0.0, 90.0, 90.0);
        assert_point(&rotation(r, RotateOrder::Xyz), DVec3::X, -DVec3::Z);
        assert_point(&rotation(r, RotateOrder::Zyx), DVec3::X, DVec3::Y);

        for v in 0..6 {
            assert!(RotateOrder::from_maya(v).is_some());
        }
        assert_eq!(RotateOrder::from_maya(6), None);
    }

    #[test]
    fn rotate_pivot() {
        // 90 degrees about Z around the pivot (1, 0, 0): (2, 0, 0) -> (1, 1, 0),
        // and the pivot itself stays.
        let a = TransformAttrs {
            rotate: deg(0.0, 0.0, 90.0),
            rotate_pivot: DVec3::new(1.0, 0.0, 0.0),
            ..TransformAttrs::default()
        };
        let m = transform_matrix(&a);
        assert_point(&m, DVec3::new(2.0, 0.0, 0.0), DVec3::new(1.0, 1.0, 0.0));
        assert_point(&m, DVec3::new(1.0, 0.0, 0.0), DVec3::new(1.0, 0.0, 0.0));
    }

    #[test]
    fn scale_pivot_and_translate() {
        // Scale 2 around (1, 1, 1), then translate (10, 0, 0):
        // (2, 1, 1) -> (3, 1, 1) -> (13, 1, 1).
        let a = TransformAttrs {
            translate: DVec3::new(10.0, 0.0, 0.0),
            scale: DVec3::splat(2.0),
            scale_pivot: DVec3::ONE,
            ..TransformAttrs::default()
        };
        let m = transform_matrix(&a);
        assert_point(&m, DVec3::new(2.0, 1.0, 1.0), DVec3::new(13.0, 1.0, 1.0));
        assert_point(&m, DVec3::ONE, DVec3::new(11.0, 1.0, 1.0));
    }

    #[test]
    fn pivot_translations() {
        // rpt and spt are plain translations in their places in the chain.
        let a = TransformAttrs {
            rotate_pivot_translate: DVec3::new(0.0, 1.0, 0.0),
            scale_pivot_translate: DVec3::new(0.0, 0.0, 2.0),
            ..TransformAttrs::default()
        };
        assert_point(
            &transform_matrix(&a),
            DVec3::ZERO,
            DVec3::new(0.0, 1.0, 2.0),
        );
    }

    #[test]
    fn full_transform_chain() {
        // Expected from Maya's row-vector formula, step by step for the point
        // p = (1, 0, 0):
        //   SP^-1: (1,0,0) - (0,1,0)      = (1,-1,0)
        //   S (2,1,1)                     = (2,-1,0)
        //   SH (xy = 0.5): x += 0.5 * y   = (1.5,-1,0)
        //   SP                            = (1.5,0,0)
        //   ST (0,0,1)                    = (1.5,0,1)
        //   RP^-1: - (1,0,0)              = (0.5,0,1)
        //   RA (0,0,90): +X -> +Y         = (0,0.5,1)
        //   R (90,0,0) xyz: +Y -> +Z, +Z -> -Y = (0,-1,0.5)
        //   RP                            = (1,-1,0.5)
        //   RT (0,0,0), T (0,0,5)         = (1,-1,5.5)
        let a = TransformAttrs {
            translate: DVec3::new(0.0, 0.0, 5.0),
            rotate: deg(90.0, 0.0, 0.0),
            scale: DVec3::new(2.0, 1.0, 1.0),
            shear: DVec3::new(0.5, 0.0, 0.0),
            rotate_pivot: DVec3::X,
            scale_pivot: DVec3::Y,
            scale_pivot_translate: DVec3::Z,
            rotate_axis: deg(0.0, 0.0, 90.0),
            ..TransformAttrs::default()
        };
        let m = transform_matrix(&a);
        assert_point(&m, DVec3::X, DVec3::new(1.0, -1.0, 5.5));
    }

    #[test]
    fn shear_components() {
        // Row vectors: x' = x + xy*y + xz*z, y' = y + yz*z.
        let a = TransformAttrs {
            shear: DVec3::new(1.0, 2.0, 3.0),
            ..TransformAttrs::default()
        };
        assert_point(
            &transform_matrix(&a),
            DVec3::new(0.0, 1.0, 1.0),
            DVec3::new(3.0, 4.0, 1.0),
        );
    }

    #[test]
    fn joint_chain_order() {
        // p = (1, 0, 0):
        //   S (2,2,2)                 = (2,0,0)
        //   RA (0,90,0): +X -> -Z     = (0,0,-2)
        //   R (90,0,0): -Z -> +Y      = (0,2,0)
        //   JO (0,0,90): +Y -> -X     = (-2,0,0)
        //   IS (1/2,1,1)              = (-1,0,0)
        //   T (0,3,0)                 = (-1,3,0)
        let a = TransformAttrs {
            translate: DVec3::new(0.0, 3.0, 0.0),
            rotate: deg(90.0, 0.0, 0.0),
            scale: DVec3::splat(2.0),
            rotate_axis: deg(0.0, 90.0, 0.0),
            joint_orient: deg(0.0, 0.0, 90.0),
            inverse_scale: Some(DVec3::new(2.0, 1.0, 1.0)),
            ..TransformAttrs::default()
        };
        assert_point(&joint_matrix(&a), DVec3::X, DVec3::new(-1.0, 3.0, 0.0));
    }

    fn hierarchy(text: &str) -> (scene::NodeGraph, Hierarchy, Vec<String>) {
        let built = scene::from_ma(&ma::parse(text.as_bytes()).unwrap());
        assert!(built.warnings.is_empty(), "{:?}", built.warnings);
        let mut warnings = Vec::new();
        let h = build_hierarchy(&built.graph, &mut warnings);
        (built.graph, h, warnings)
    }

    #[test]
    fn reads_attributes_from_the_scene() {
        let (_, h, warnings) = hierarchy(
            r#"currentUnit -l centimeter -a degree -t film;
createNode transform -n "a";
	setAttr ".t" -type "double3" 1 2 3 ;
	setAttr ".tx" 5;
	setAttr ".r" -type "double3" 0 0 90 ;
	setAttr ".ro" 5;
	setAttr ".rp" -type "double3" 1 0 0 ;
	setAttr ".rpt" -type "double3" 0 0 0 ;
	setAttr ".v" no;
"#,
        );
        assert!(warnings.is_empty(), "{warnings:?}");
        let a = &h.roots[0];
        assert_eq!((a.name.as_str(), a.path.as_str()), ("a", "|a"));
        assert!(!a.visible);
        // Rotate (2,0,0) about Z around (1,0,0) -> (1,1,0), then t = (5,2,3).
        assert_point(
            &a.local,
            DVec3::new(2.0, 0.0, 0.0),
            DVec3::new(6.0, 3.0, 3.0),
        );
        assert_matrix(&a.world, &a.local);
    }

    #[test]
    fn radians_scene() {
        let (_, h, _) = hierarchy(
            "currentUnit -a radian;\ncreateNode transform -n \"a\";\n\tsetAttr \".rz\" 1.5707963267948966;\n",
        );
        assert_point(&h.roots[0].local, DVec3::X, DVec3::Y);
    }

    #[test]
    fn world_matrices_follow_the_hierarchy() {
        let (g, h, _) = hierarchy(
            r#"createNode transform -n "grp";
	setAttr ".t" -type "double3" 10 0 0 ;
	setAttr ".s" -type "double3" 2 2 2 ;
createNode transform -n "child" -p "grp";
	setAttr ".t" -type "double3" 1 0 0 ;
createNode transform -n "free" -p "grp";
	setAttr ".t" -type "double3" 1 0 0 ;
	setAttr ".it" no;
createNode mesh -n "childShape" -p "child";
"#,
        );
        let grp = &h.roots[0];
        let child = &grp.children[0];
        assert_eq!(child.path, "|grp|child");
        assert_point(&child.world, DVec3::ZERO, DVec3::new(12.0, 0.0, 0.0));
        assert_eq!(child.shapes, vec![g.find("childShape").unwrap()]);
        let free = &grp.children[1];
        assert_point(&free.world, DVec3::ZERO, DVec3::new(1.0, 0.0, 0.0));
        assert_eq!(
            h.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(),
            ["grp", "child", "free"]
        );
    }

    #[test]
    fn joints_use_orient_and_inverse_scale() {
        let (_, h, _) = hierarchy(
            r#"createNode joint -n "root";
	setAttr ".s" -type "double3" 2 2 2 ;
createNode joint -n "tip" -p "root";
	setAttr ".t" -type "double3" 3 0 0 ;
	setAttr ".jo" -type "double3" 0 0 90 ;
createNode joint -n "nossc" -p "root";
	setAttr ".t" -type "double3" 3 0 0 ;
	setAttr ".ssc" no;
connectAttr "root.s" "tip.is";
connectAttr "root.s" "nossc.is";
"#,
        );
        let root = &h.roots[0];
        assert_eq!(root.kind, TransformKind::Joint);
        let tip = &root.children[0];
        // Local: JO turns +X into +Y, IS halves it, then t = (3,0,0).
        assert_point(&tip.local, DVec3::X, DVec3::new(3.0, 0.5, 0.0));
        // World: the root's scale 2 is compensated: (1,0,0) -> (6,1,0).
        assert_point(&tip.world, DVec3::X, DVec3::new(6.0, 1.0, 0.0));
        let nossc = &root.children[1];
        assert_point(&nossc.local, DVec3::X, DVec3::new(4.0, 0.0, 0.0));
    }

    #[test]
    fn instances_appear_under_each_parent() {
        let (g, h, _) = hierarchy(
            r#"createNode transform -n "a";
createNode mesh -n "aShape" -p "a";
createNode transform -n "b";
	setAttr ".t" -type "double3" 5 0 0 ;
parent -s -nc -r -add "|a|aShape" "b";
"#,
        );
        let shape = g.find("|b|aShape").unwrap();
        assert_eq!(g.find("|a|aShape").unwrap(), shape);
        assert_eq!(h.roots[0].shapes, vec![shape]);
        assert_eq!(h.roots[1].shapes, vec![shape]);
    }

    #[test]
    fn instanced_transforms_are_duplicated() {
        let (_, h, _) = hierarchy(
            r#"createNode transform -n "a";
createNode transform -n "leaf" -p "a";
createNode transform -n "b";
	setAttr ".t" -type "double3" 0 7 0 ;
parent -add "|a|leaf" "b";
"#,
        );
        let paths: Vec<&str> = h.iter().map(|t| t.path.as_str()).collect();
        assert_eq!(paths, ["|a", "|a|leaf", "|b", "|b|leaf"]);
        let leaf_b = &h.roots[1].children[0];
        assert_point(&leaf_b.world, DVec3::ZERO, DVec3::new(0.0, 7.0, 0.0));
    }

    #[test]
    fn bad_rotate_order_is_a_warning() {
        let (_, h, warnings) = hierarchy("createNode transform -n \"a\";\n\tsetAttr \".ro\" 9;\n");
        assert_eq!(h.roots.len(), 1);
        assert_eq!(warnings, vec!["|a: unknown rotate order 9; using xyz"]);
    }

    #[test]
    fn cycles_are_refused() {
        let mut g = scene::NodeGraph::new();
        let a = g.add_node("a", "transform", None);
        let b = g.add_node("b", "transform", Some(a));
        assert!(g.add_instance_parent(a, b).is_err());
        assert!(g.set_parent(a, Some(b)).is_err());
        assert!(g.set_parent(a, Some(a)).is_err());
        let mut warnings = Vec::new();
        let h = build_hierarchy(&g, &mut warnings);
        let paths: Vec<&str> = h.iter().map(|t| t.path.as_str()).collect();
        assert_eq!(paths, ["|a", "|a|b"]);
        assert_eq!(warnings, Vec::<String>::new());
    }

    #[test]
    fn usd_rows_put_translation_in_row_3() {
        let m = DMat4::from_translation(DVec3::new(1.0, 2.0, 3.0));
        assert_eq!(scene::model::usd_rows(&m)[3], [1.0, 2.0, 3.0, 1.0]);
    }
}
