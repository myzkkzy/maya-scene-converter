//! Triangulates a planar polygon with holes.
//!
//! USD meshes have no faces with holes, so Maya faces with hole loops are
//! split into triangles. The method is the classic one described by David
//! Eberly, "Triangulation by Ear Clipping" (Geometric Tools): each hole is
//! joined to the outer loop by a bridge edge, which gives one simple polygon,
//! and ears are cut from it until one triangle is left.

use glam::{DVec2, DVec3};

/// A loop of corner ids; `points[id]` is the corner's 3D position.
pub type Loop = Vec<usize>;

/// Triangles (corner ids, in the outer loop's winding) covering `outer`
/// minus `holes`, and whether clipping went cleanly. `false` means the
/// polygon was broken (self-intersecting, for example) and some triangles
/// were cut without being proper ears.
pub fn triangulate(points: &[DVec3], outer: &Loop, holes: &[Loop]) -> (Vec<[usize; 3]>, bool) {
    let normal = newell(points, outer);
    let (u, v) = basis(normal);
    let flat = |id: usize| DVec2::new(points[id].dot(u), points[id].dot(v));

    // Work on 2D positions; the outer loop is counter-clockwise in this
    // basis (its Newell normal is the basis normal).
    let mut polygon: Vec<usize> = outer.clone();
    let mut holes: Vec<Loop> = holes
        .iter()
        .filter(|h| h.len() >= 3)
        .map(|h| {
            let mut h = h.clone();
            // Holes must wind the other way (clockwise).
            if signed_area(&h, &flat) > 0.0 {
                h.reverse();
            }
            h
        })
        .collect();

    // Bridge the holes, rightmost first.
    holes.sort_by(|a, b| {
        let ax = a.iter().map(|&i| flat(i).x).fold(f64::MIN, f64::max);
        let bx = b.iter().map(|&i| flat(i).x).fold(f64::MIN, f64::max);
        bx.total_cmp(&ax)
    });
    for hole in &holes {
        bridge(&mut polygon, hole, &flat);
    }

    clip_ears(polygon, &flat)
}

/// The Newell normal (twice the area vector) of a loop.
pub fn newell(points: &[DVec3], ids: &[usize]) -> DVec3 {
    let mut n = DVec3::ZERO;
    for (k, &a) in ids.iter().enumerate() {
        let (p, q) = (points[a], points[ids[(k + 1) % ids.len()]]);
        n += DVec3::new(
            (p.y - q.y) * (p.z + q.z),
            (p.z - q.z) * (p.x + q.x),
            (p.x - q.x) * (p.y + q.y),
        );
    }
    n
}

/// Two unit vectors `u`, `v` with `u x v` along `normal`.
fn basis(normal: DVec3) -> (DVec3, DVec3) {
    let n = normal.try_normalize().unwrap_or(DVec3::Z);
    let helper = if n.x.abs() < 0.9 { DVec3::X } else { DVec3::Y };
    let u = helper.cross(n).normalize();
    let v = n.cross(u);
    (u, v)
}

fn signed_area(ids: &[usize], flat: &impl Fn(usize) -> DVec2) -> f64 {
    let mut a = 0.0;
    for (k, &i) in ids.iter().enumerate() {
        let (p, q) = (flat(i), flat(ids[(k + 1) % ids.len()]));
        a += p.perp_dot(q);
    }
    a / 2.0
}

/// `> 0` when `a`, `b`, `c` turn counter-clockwise.
fn cross(a: DVec2, b: DVec2, c: DVec2) -> f64 {
    (b - a).perp_dot(c - a)
}

/// Joins `hole` to `polygon` with a bridge from the hole's rightmost vertex
/// `m` to a visible polygon vertex `p`: `... p, m, hole..., m, p, ...`.
fn bridge(polygon: &mut Vec<usize>, hole: &Loop, flat: &impl Fn(usize) -> DVec2) {
    let (mi, &m) = hole
        .iter()
        .enumerate()
        .max_by(|a, b| flat(*a.1).x.total_cmp(&flat(*b.1).x))
        .expect("holes have vertices");
    let mp = flat(m);

    // Cast a ray to +x from m and find what it hits first: a vertex lying on
    // the ray, or the inside of an edge that crosses it.
    let n = polygon.len();
    let at = |j: usize| flat(polygon[j % n]);
    let mut best: Option<(f64, Hit)> = None;
    let mut consider = |x: f64, hit: Hit| {
        let better = match best {
            None => true,
            // On a tie a vertex wins: it is the hit point itself.
            Some((bx, b)) => {
                x < bx || (x == bx && matches!((hit, b), (Hit::Vertex(_), Hit::Edge(_))))
            }
        };
        if better {
            best = Some((x, hit));
        }
    };
    for j in 0..n {
        let v = at(j);
        // A vertex on the ray. The same place can appear twice in the polygon
        // (the ends of an earlier bridge); take the copy whose corner opens
        // towards m.
        if v.y == mp.y && v.x >= mp.x && wedge_contains(at(j + n - 1), v, at(j + 1), mp - v) {
            consider(v.x, Hit::Vertex(j));
        }
        let (a, b) = (v, at(j + 1));
        if (a.y < mp.y && b.y > mp.y) || (a.y > mp.y && b.y < mp.y) {
            let x = a.x + (mp.y - a.y) / (b.y - a.y) * (b.x - a.x);
            if x >= mp.x {
                consider(x, Hit::Edge(j));
            }
        }
    }
    let target = match best {
        Some((_, Hit::Vertex(j))) => j,
        None => {
            // No edge to the right (broken input): bridge to the nearest vertex.
            (0..polygon.len())
                .min_by(|&a, &b| {
                    flat(polygon[a])
                        .distance_squared(mp)
                        .total_cmp(&flat(polygon[b]).distance_squared(mp))
                })
                .expect("polygon has vertices")
        }
        Some((hit_x, Hit::Edge(k))) => {
            let next = (k + 1) % polygon.len();
            let hit = DVec2::new(hit_x, mp.y);
            // The edge end with the larger x is the first candidate.
            let candidate = if flat(polygon[k]).x > flat(polygon[next]).x {
                k
            } else {
                next
            };
            let pp = flat(polygon[candidate]);
            // A reflex vertex inside the triangle (m, hit, p) would block the
            // bridge; take the one closest in angle to the ray instead.
            let mut chosen = candidate;
            let mut best_key = (f64::MAX, f64::MAX);
            for j in 0..polygon.len() {
                if j == candidate {
                    continue;
                }
                let q = flat(polygon[j]);
                let prev = flat(polygon[(j + polygon.len() - 1) % polygon.len()]);
                let after = flat(polygon[(j + 1) % polygon.len()]);
                let reflex = cross(prev, q, after) <= 0.0;
                if reflex
                    && q != mp
                    && inside_triangle(q, mp, hit, pp)
                    && wedge_contains(prev, q, after, mp - q)
                {
                    // Smallest angle to the ray first, then the nearest.
                    let d = q - mp;
                    let key = (d.y.abs().atan2(d.x), d.length_squared());
                    if key < best_key {
                        best_key = key;
                        chosen = j;
                    }
                }
            }
            chosen
        }
    };

    // The target's place can appear more than once (the ends of earlier
    // bridges). Bridge from the copy whose corner opens towards m, or the
    // new bridge would cross the earlier ones.
    let target_point = at(target);
    let target = (0..n)
        .filter(|&j| at(j) == target_point)
        .find(|&j| wedge_contains(at(j + n - 1), at(j), at(j + 1), mp - at(j)))
        .unwrap_or(target);
    let p = polygon[target];
    let mut joined = Vec::with_capacity(polygon.len() + hole.len() + 2);
    joined.extend_from_slice(&polygon[..=target]);
    joined.extend(hole[mi..].iter().chain(&hole[..mi]));
    joined.push(m);
    joined.push(p);
    joined.extend_from_slice(&polygon[target + 1..]);
    *polygon = joined;
}

/// What the ray from a hole's rightmost vertex hits.
#[derive(Debug, Clone, Copy)]
enum Hit {
    /// A polygon vertex on the ray (its position in the polygon).
    Vertex(usize),
    /// The inside of the edge starting at this position.
    Edge(usize),
}

/// Whether the direction `d` from `v` points into the polygon at the corner
/// `prev`, `v`, `next` of a counter-clockwise polygon: it lies in the angle
/// swept counter-clockwise from the outgoing edge to the incoming one.
fn wedge_contains(prev: DVec2, v: DVec2, next: DVec2, d: DVec2) -> bool {
    let tau = std::f64::consts::TAU;
    let angle = |w: DVec2| w.y.atan2(w.x);
    let out = angle(next - v);
    let sweep = (angle(prev - v) - out).rem_euclid(tau);
    let to_d = (angle(d) - out).rem_euclid(tau);
    // A zero sweep is a spike (the corner turns back on itself): everything
    // around it is inside.
    sweep == 0.0 || (to_d > 0.0 && to_d < sweep)
}

/// Whether `p` is inside or on the triangle `a`, `b`, `c` (either winding).
fn inside_triangle(p: DVec2, a: DVec2, b: DVec2, c: DVec2) -> bool {
    let (d1, d2, d3) = (cross(a, b, p), cross(b, c, p), cross(c, a, p));
    let neg = d1 < 0.0 || d2 < 0.0 || d3 < 0.0;
    let pos = d1 > 0.0 || d2 > 0.0 || d3 > 0.0;
    !(neg && pos)
}

fn clip_ears(mut polygon: Vec<usize>, flat: &impl Fn(usize) -> DVec2) -> (Vec<[usize; 3]>, bool) {
    let mut triangles = Vec::with_capacity(polygon.len().saturating_sub(2));
    let mut complete = true;
    while polygon.len() > 3 {
        let n = polygon.len();
        let ear = (0..n).find(|&k| is_ear(&polygon, k, flat));
        let k = ear.unwrap_or_else(|| {
            // No ear (self-intersecting or degenerate input): cut the
            // flattest convex-looking corner so that the loop still ends.
            complete = false;
            (0..n)
                .max_by(|&a, &b| {
                    corner_turn(&polygon, a, flat).total_cmp(&corner_turn(&polygon, b, flat))
                })
                .expect("polygon has vertices")
        });
        let (prev, next) = ((k + n - 1) % n, (k + 1) % n);
        triangles.push([polygon[prev], polygon[k], polygon[next]]);
        polygon.remove(k);
    }
    if polygon.len() == 3 {
        triangles.push([polygon[0], polygon[1], polygon[2]]);
    }
    (triangles, complete)
}

fn corner_turn(polygon: &[usize], k: usize, flat: &impl Fn(usize) -> DVec2) -> f64 {
    let n = polygon.len();
    cross(
        flat(polygon[(k + n - 1) % n]),
        flat(polygon[k]),
        flat(polygon[(k + 1) % n]),
    )
}

fn is_ear(polygon: &[usize], k: usize, flat: &impl Fn(usize) -> DVec2) -> bool {
    let n = polygon.len();
    let (a, b, c) = (
        flat(polygon[(k + n - 1) % n]),
        flat(polygon[k]),
        flat(polygon[(k + 1) % n]),
    );
    if cross(a, b, c) <= 0.0 {
        return false; // reflex or degenerate
    }
    // No other vertex may lie in the triangle. Vertices at the same place as
    // a corner (the two ends of a bridge) do not count.
    polygon.iter().enumerate().all(|(j, &id)| {
        if j == k || j == (k + n - 1) % n || j == (k + 1) % n {
            return true;
        }
        let p = flat(id);
        p == a || p == b || p == c || !inside_triangle(p, a, b, c)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(points: &[DVec3], triangles: &[[usize; 3]]) -> DVec3 {
        triangles
            .iter()
            .map(|t| newell(points, t) / 2.0)
            .fold(DVec3::ZERO, |a, b| a + b)
    }

    #[test]
    fn convex_polygon_without_holes() {
        let points = vec![
            DVec3::new(0.0, 0.0, 0.0),
            DVec3::new(1.0, 0.0, 0.0),
            DVec3::new(1.0, 1.0, 0.0),
            DVec3::new(0.0, 1.0, 0.0),
        ];
        let (tris, complete) = triangulate(&points, &vec![0, 1, 2, 3], &[]);
        assert!(complete);
        assert_eq!(tris.len(), 2);
        assert!(area(&points, &tris).abs_diff_eq(DVec3::new(0.0, 0.0, 1.0), 1e-12));
    }

    #[test]
    fn concave_polygon() {
        // An L shape (area 3) in the XZ plane, wound so that +Y is its normal.
        let pts = [
            (0.0, 0.0),
            (0.0, 2.0),
            (1.0, 2.0),
            (1.0, 1.0),
            (2.0, 1.0),
            (2.0, 0.0),
        ];
        let points: Vec<DVec3> = pts.iter().map(|&(x, z)| DVec3::new(x, 0.0, z)).collect();
        let outer: Loop = (0..6).collect();
        assert!(newell(&points, &outer).y > 0.0);
        let (tris, complete) = triangulate(&points, &outer, &[]);
        assert!(complete);
        assert_eq!(tris.len(), 4);
        assert!(area(&points, &tris).abs_diff_eq(DVec3::new(0.0, 3.0, 0.0), 1e-12));
    }

    #[test]
    fn square_with_a_hole() {
        // Outer 4x4 square (counter-clockwise from +Z), hole 2x2 in the middle.
        let mut points = vec![
            DVec3::new(0.0, 0.0, 0.0),
            DVec3::new(4.0, 0.0, 0.0),
            DVec3::new(4.0, 4.0, 0.0),
            DVec3::new(0.0, 4.0, 0.0),
        ];
        points.extend([
            DVec3::new(1.0, 1.0, 0.0),
            DVec3::new(3.0, 1.0, 0.0),
            DVec3::new(3.0, 3.0, 0.0),
            DVec3::new(1.0, 3.0, 0.0),
        ]);
        // The hole is given counter-clockwise too; it is reversed internally.
        let (tris, complete) = triangulate(&points, &vec![0, 1, 2, 3], &[vec![4, 5, 6, 7]]);
        assert!(complete);
        // n + 2h - 2 triangles for n vertices and h holes: 8 + 2 - 2.
        assert_eq!(tris.len(), 8);
        assert!(area(&points, &tris).abs_diff_eq(DVec3::new(0.0, 0.0, 12.0), 1e-12));
        // Every triangle keeps the outer loop's winding.
        for t in &tris {
            assert!(newell(&points, t).z > 0.0, "{t:?}");
        }
    }

    #[test]
    fn holes_aligned_on_the_same_rows() {
        // Three holes whose top and bottom edges lie on the same lines, as in
        // lettering: the ray from one hole's corner runs exactly through the
        // corners of the next hole.
        let mut points = vec![
            DVec3::new(0.0, 0.0, 0.0),
            DVec3::new(10.0, 0.0, 0.0),
            DVec3::new(10.0, 2.0, 0.0),
            DVec3::new(0.0, 2.0, 0.0),
        ];
        let mut holes = Vec::new();
        for x in [1.0, 4.0, 7.0] {
            let base = points.len();
            points.extend([
                DVec3::new(x, 0.5, 0.0),
                DVec3::new(x, 1.5, 0.0),
                DVec3::new(x + 2.0, 1.5, 0.0),
                DVec3::new(x + 2.0, 0.5, 0.0),
            ]);
            holes.push((base..base + 4).collect::<Loop>());
        }
        let (tris, complete) = triangulate(&points, &vec![0, 1, 2, 3], &holes);
        assert!(complete);
        let total = area(&points, &tris);
        assert!(
            total.abs_diff_eq(DVec3::new(0.0, 0.0, 14.0), 1e-12),
            "{total}"
        );
        // No triangle is flipped (each one keeps the outer winding).
        for t in &tris {
            assert!(newell(&points, t).z >= -1e-12, "{t:?}");
        }
    }

    #[test]
    fn two_holes_in_a_tilted_plane() {
        // A 6x2 rectangle with two 1x1 holes, rotated out of the XY plane.
        let rot = glam::DQuat::from_euler(glam::EulerRot::XYZ, 0.3, 1.1, -0.4);
        let raw = [
            (0.0, 0.0),
            (6.0, 0.0),
            (6.0, 2.0),
            (0.0, 2.0),
            (1.0, 0.5),
            (2.0, 0.5),
            (2.0, 1.5),
            (1.0, 1.5),
            (4.0, 0.5),
            (4.0, 1.5),
            (5.0, 1.5),
            (5.0, 0.5),
        ];
        let points: Vec<DVec3> = raw
            .iter()
            .map(|&(x, y)| rot * DVec3::new(x, y, 0.0))
            .collect();
        let (tris, complete) = triangulate(
            &points,
            &vec![0, 1, 2, 3],
            &[vec![4, 5, 6, 7], vec![8, 9, 10, 11]],
        );
        assert!(complete);
        assert_eq!(tris.len(), 4 + 8 + 4 - 2);
        assert!(area(&points, &tris).abs_diff_eq(rot * DVec3::new(0.0, 0.0, 10.0), 1e-9));
    }
}
