//! Converts the mesh fixtures to `.usda` (#10): counts of vertices, faces
//! and UVs, normals, and the written file. The files are also written to
//! `out/fixtures/` for a look in Blender (docs/testing.md).

mod common;

use glam::DVec3;
use msc::build::{dag, mesh, shading, units};
use msc::scene::model::Mesh;
use msc::{ma, scene, usd};

/// Builds the meshes of a fixture and writes its `.usda` to `out/fixtures/`.
fn convert(name: &str) -> (Vec<Mesh>, String) {
    let built = scene::from_ma(&ma::read(&common::fixture(name)).unwrap());
    let mut warnings = built.warnings.clone();
    let hierarchy = dag::build_hierarchy(&built.graph, &mut warnings);
    let mut meshes = mesh::build_meshes(&built.graph, &mut warnings);
    let materials = shading::assign_materials(&built.graph, &mut meshes, &mut warnings);
    let units = units::scene_units(&built.graph, &mut warnings);
    assert!(warnings.is_empty(), "{name}: {warnings:?}");
    let mut layer = usd::scene_layer(&hierarchy, &meshes, &materials, &[], &Default::default());
    usd::set_units(&mut layer, &units);
    let text = usd::to_usda(&layer);
    check_syntax(&text);
    let dir = common::out_dir().join("fixtures");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(name.replace(".ma", ".usda")), &text).unwrap();
    (meshes, text)
}

/// Brackets outside strings are balanced and properly nested.
fn check_syntax(text: &str) {
    let mut stack = Vec::new();
    let mut in_string = false;
    let mut escaped = false;
    for c in text.chars() {
        if in_string {
            match (escaped, c) {
                (false, '\\') => escaped = true,
                (false, '"') => in_string = false,
                _ => escaped = false,
            }
            continue;
        }
        match c {
            '"' => in_string = true,
            '(' | '[' | '{' => stack.push(c),
            ')' | ']' | '}' => {
                let open = stack.pop().expect("unbalanced closing bracket");
                assert_eq!(
                    (open, c).0,
                    match c {
                        ')' => '(',
                        ']' => '[',
                        _ => '{',
                    }
                );
            }
            _ => {}
        }
    }
    assert!(
        stack.is_empty() && !in_string,
        "unclosed brackets or string"
    );
}

fn assert_counts(m: &Mesh, points: usize, faces: usize, face_vertices: usize) {
    assert_eq!(m.points.len(), points, "points");
    assert_eq!(m.face_vertex_counts.len(), faces, "faces");
    assert_eq!(m.face_vertex_indices.len(), face_vertices, "face-vertices");
    assert_eq!(
        m.face_vertex_counts.iter().sum::<u32>() as usize,
        face_vertices
    );
    assert_eq!(m.normals.len(), face_vertices, "normals");
    for set in &m.uv_sets {
        assert_eq!(
            set.indices.len(),
            face_vertices,
            "UV indices of {}",
            set.name
        );
    }
}

#[test]
fn cube() {
    let (meshes, text) = convert("cube.ma");
    let m = &meshes[0];
    assert_counts(m, 8, 6, 24);
    assert_eq!(m.uv_sets.len(), 1);
    assert_eq!(m.uv_sets[0].values.len(), 14);
    assert_eq!(&m.uv_sets[0].indices[..4], &[0, 1, 3, 2]);
    // Hard edges: each face has one flat, outward normal.
    for (f, corners) in m.normals.chunks(4).enumerate() {
        let center: DVec3 = m.face_vertex_indices[f * 4..f * 4 + 4]
            .iter()
            .map(|&i| m.points[i as usize])
            .sum::<DVec3>()
            / 4.0;
        for n in corners {
            assert!(n.abs_diff_eq(center * 2.0, 1e-12), "face {f}: {n}");
        }
    }
    assert!(text.contains("def Xform \"pCube1\""));
    assert!(text.contains("def Mesh \"pCube1Shape\""));
    // The whole cube uses the default material.
    assert!(
        text.contains("rel material:binding = </pCube1/Looks/lambert1>"),
        "{text}"
    );
    assert!(text.contains("def Material \"lambert1\""));
}

#[test]
fn cube_two_materials() {
    let (meshes, text) = convert("cube_two_materials.ma");
    let m = &meshes[0];
    assert_counts(m, 8, 6, 24);
    let groups = &m.materials[0].face_groups;
    let faces: Vec<&[u32]> = groups.iter().map(|g| g.faces.as_slice()).collect();
    assert_eq!(faces, [&[0, 1, 2][..], &[3, 4, 5][..]]);
    assert_eq!(m.materials[0].whole, None);
    for expected in [
        "uniform token subsetFamily:materialBind:familyType = \"nonOverlapping\"",
        "def GeomSubset \"red\" (\n            prepend apiSchemas = [\"MaterialBindingAPI\"]\n        )",
        "int[] indices = [0, 1, 2]",
        "rel material:binding = </pCube1/Looks/red>",
        "def GeomSubset \"blue\"",
        "int[] indices = [3, 4, 5]",
        "rel material:binding = </pCube1/Looks/blue>",
        "def Material \"red\"",
        "def Material \"blue\"",
    ] {
        assert!(text.contains(expected), "missing {expected}:\n{text}");
    }
    // The mesh itself has no binding: every face is in a subset.
    assert!(!text.contains("def Mesh \"pCube1Shape\" ("), "{text}");
}

#[test]
fn plane() {
    let (meshes, _) = convert("plane.ma");
    let m = &meshes[0];
    assert_counts(m, 9, 4, 16);
    assert_eq!(m.uv_sets[0].values.len(), 9);
    assert_eq!(m.uv_sets[0].indices, m.face_vertex_indices);
    // Soft edges on a flat plane: every normal is +Y.
    assert!(m.normals.iter().all(|n| n.abs_diff_eq(DVec3::Y, 1e-12)));
}

#[test]
fn uv_sets() {
    let (meshes, text) = convert("uv_sets.ma");
    let m = &meshes[0];
    assert_counts(m, 4, 1, 4);
    let names: Vec<&str> = m.uv_sets.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["map1", "lightmap"]);
    assert_eq!(m.uv_sets[1].values[0], [0.25, 0.25]);
    assert!(text.contains("texCoord2f[] primvars:st = [(0, 0), (1, 0), (1, 1), (0, 1)]"));
    assert!(text.contains(
        "texCoord2f[] primvars:st1 = [(0.25, 0.25), (0.75, 0.25), (0.75, 0.75), (0.25, 0.75)]"
    ));
}

#[test]
fn face_with_hole() {
    let (meshes, _) = convert("face_with_hole.ma");
    let m = &meshes[0];
    // 8 vertices and 1 hole: 8 + 2 - 2 triangles.
    assert_counts(m, 8, 8, 24);
    let area: f64 = m
        .face_vertex_indices
        .chunks(3)
        .map(|t| {
            let [a, b, c] = [t[0], t[1], t[2]].map(|i| m.points[i as usize]);
            (b - a).cross(c - a).y / 2.0
        })
        .sum();
    assert!((area - 12.0).abs() < 1e-12, "{area}");
}
