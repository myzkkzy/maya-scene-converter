//! Converts the shader fixture (#14): each surface shader becomes the
//! expected UsdPreviewSurface inputs (docs/architecture.md).

mod common;

use msc::build::{dag, mesh, shading};
use msc::scene::model::{Material, Surface};
use msc::{ma, scene, usd};

fn materials() -> (Vec<Material>, Vec<String>, String) {
    let built = scene::from_ma(&ma::read(&common::fixture("shaders.ma")).unwrap());
    assert!(built.warnings.is_empty(), "{:?}", built.warnings);
    let mut warnings = Vec::new();
    let hierarchy = dag::build_hierarchy(&built.graph, &mut warnings);
    let mut meshes = mesh::build_meshes(&built.graph, &mut warnings);
    let materials = shading::assign_materials(&built.graph, &mut meshes, &mut warnings);
    let text = usd::to_usda(&usd::scene_layer(
        &hierarchy,
        &meshes,
        &materials,
        &[],
        &Default::default(),
    ));
    let dir = common::out_dir().join("fixtures");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("shaders.usda"), &text).unwrap();
    (materials, warnings, text)
}

fn surface<'a>(materials: &'a [Material], name: &str) -> &'a Surface {
    &materials
        .iter()
        .find(|m| m.name == name)
        .unwrap_or_else(|| panic!("no material {name}"))
        .surface
}

fn assert_close(got: f64, expected: f64, what: &str) {
    assert!((got - expected).abs() < 1e-9, "{what}: {got} != {expected}");
}

fn assert_color(got: [f64; 3], expected: [f64; 3], what: &str) {
    for i in 0..3 {
        assert_close(got[i], expected[i], what);
    }
}

#[test]
fn lambert() {
    let (materials, _, _) = materials();
    let s = surface(&materials, "lambertMat");
    // color x diffuse, 1 - transparency, incandescence, no highlight.
    assert_color(s.diffuse_color, [0.1, 0.2, 0.3], "diffuseColor");
    assert_close(s.opacity, 0.7, "opacity");
    assert_color(s.emissive_color, [0.1, 0.0, 0.0], "emissiveColor");
    assert!(s.use_specular_workflow);
    assert_color(s.specular_color, [0.0; 3], "specularColor");
}

#[test]
fn blinn() {
    let (materials, _, _) = materials();
    let s = surface(&materials, "blinnMat");
    assert_color(s.diffuse_color, [0.8; 3], "diffuseColor");
    assert!(s.use_specular_workflow);
    assert_color(s.specular_color, [0.9, 0.8, 0.7], "specularColor");
    assert_close(s.roughness, 0.25, "roughness = eccentricity");
}

#[test]
fn phong() {
    let (materials, _, _) = materials();
    let s = surface(&materials, "phongMat");
    // Default color 0.5 x diffuse 0.8, default specular color 0.5.
    assert_color(s.diffuse_color, [0.4; 3], "diffuseColor");
    assert_color(s.specular_color, [0.5; 3], "specularColor");
    assert_close(s.roughness, (2.0f64 / 32.0).powf(0.25), "roughness");
}

#[test]
fn standard_surface() {
    let (materials, _, _) = materials();
    let s = surface(&materials, "standardMat");
    // Default base weight 1.0.
    assert_color(s.diffuse_color, [0.1, 0.2, 0.3], "diffuseColor");
    assert!(!s.use_specular_workflow);
    assert_close(s.metallic, 1.0, "metallic");
    assert_close(s.roughness, 0.4, "roughness");
    assert_close(s.ior, 1.6, "ior");
    assert_color(
        s.emissive_color,
        [0.5, 0.25, 0.0],
        "emission x emissionColor",
    );
    assert_close(s.opacity, 0.5, "opacity");
    assert_close(s.clearcoat, 0.25, "clearcoat");
}

#[test]
fn ai_standard_surface() {
    let (materials, _, _) = materials();
    let s = surface(&materials, "aiMat");
    // Default base weight 0.8.
    assert_color(s.diffuse_color, [0.4, 0.2, 0.8], "diffuseColor");
    assert_close(s.metallic, 0.5, "metallic");
    assert_close(s.roughness, 0.6, "roughness");
    assert_close(s.opacity, 1.0, "opacity");
}

#[test]
fn unsupported_shaders_are_grey_with_a_warning() {
    let (materials, warnings, _) = materials();
    assert_eq!(*surface(&materials, "unsupportedMat"), Surface::default());
    assert_eq!(
        warnings,
        vec!["material unsupportedMat: shader type surfaceShader is not supported; using grey"]
    );
}

#[test]
fn written_as_preview_surfaces() {
    let (_, _, text) = materials();
    assert_eq!(text.matches("def Material").count(), 6);
    assert_eq!(
        text.matches("uniform token info:id = \"UsdPreviewSurface\"")
            .count(),
        6
    );
    // Several roots: the materials are in /Looks (ADR 0018).
    for expected in [
        "token outputs:surface.connect = </Looks/blinnMat/PreviewSurface.outputs:surface>",
        "rel material:binding = </Looks/blinnMat>",
        "color3f inputs:specularColor = (0.9, 0.8, 0.7)",
        "int inputs:useSpecularWorkflow = 0",
    ] {
        assert!(text.contains(expected), "missing {expected}:\n{text}");
    }
}
