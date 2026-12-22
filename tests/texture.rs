//! File textures (#15): file nodes become UsdUVTexture shaders, and their
//! paths are written relative to the output or copied next to it (ADR 0019).

mod common;

use std::path::{Path, PathBuf};

use msc::build::{mesh, shading};
use msc::scene::model::{ColorSpace, Material, Texture, TextureOutput, UvTransform, Wrap};
use msc::{ConvertOptions, ma, scene};

fn work_dir(name: &str) -> PathBuf {
    let dir = common::out_dir().join("texture").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Converts `fixture` into `dir` and returns the USD text and the warnings.
fn convert(fixture: &str, dir: &Path, copy_textures: bool) -> (String, Vec<String>) {
    let output = dir.join(fixture).with_extension("usda");
    let options = ConvertOptions {
        output: Some(output.clone()),
        copy_textures,
        ..ConvertOptions::default()
    };
    let report = msc::convert(&common::fixture(fixture), &options).unwrap();
    (std::fs::read_to_string(output).unwrap(), report.warnings)
}

/// The materials of `texture_inputs.ma` as built (paths as in the scene).
fn materials() -> (Vec<Material>, Vec<String>) {
    let built = scene::from_ma(&ma::read(&common::fixture("texture_inputs.ma")).unwrap());
    let mut warnings = Vec::new();
    let mut meshes = mesh::build_meshes(&built.graph, &mut warnings);
    let materials = shading::assign_materials(&built.graph, &mut meshes, &mut warnings);
    (materials, warnings)
}

fn material<'a>(materials: &'a [Material], name: &str) -> &'a Material {
    materials.iter().find(|m| m.name == name).unwrap()
}

#[test]
fn textured_cube_reads_its_texture_relative_to_the_output() {
    let dir = work_dir("relative");
    let (text, warnings) = convert("textured_cube.ma", &dir, false);
    assert!(warnings.is_empty(), "{warnings:?}");
    for expected in [
        "color3f inputs:diffuseColor.connect = </pCube1/Looks/checkerMat/checkerFile.outputs:rgb>",
        "uniform token info:id = \"UsdUVTexture\"",
        // out/texture/relative -> tests/fixtures/textures
        "asset inputs:file = @../../../tests/fixtures/textures/checker.png@",
        "token inputs:sourceColorSpace = \"sRGB\"",
        // The lambert's diffuse weight.
        "float4 inputs:scale = (0.8, 0.8, 0.8, 0.8)",
        "float2 inputs:st.connect = </pCube1/Looks/checkerMat/checkerFile_place2d.outputs:result>",
        "uniform token info:id = \"UsdTransform2d\"",
        "float2 inputs:scale = (2, 2)",
        "float2 inputs:in.connect = </pCube1/Looks/checkerMat/stReader.outputs:result>",
        "uniform token info:id = \"UsdPrimvarReader_float2\"",
        "string inputs:varname = \"st\"",
    ] {
        assert!(text.contains(expected), "missing {expected}:\n{text}");
    }
}

#[test]
fn copy_textures_copies_next_to_the_output() {
    let dir = work_dir("copy");
    let (text, warnings) = convert("textured_cube.ma", &dir, true);
    assert!(warnings.is_empty(), "{warnings:?}");
    assert!(
        text.contains("asset inputs:file = @./textures/checker.png@"),
        "{text}"
    );
    assert_eq!(
        std::fs::read(dir.join("textures/checker.png")).unwrap(),
        std::fs::read(common::fixture("textures/checker.png")).unwrap()
    );
}

/// Paths of another Windows computer, on every system (#31, ADR 0028).
#[test]
fn windows_paths_are_found() {
    let dir = work_dir("windows_paths");
    let (text, warnings) = convert("windows_paths.ma", &dir, false);
    assert!(warnings.is_empty(), "{warnings:?}");
    // The names as they are on the disk, not as in the scene.
    let assets: Vec<_> = text
        .lines()
        .filter_map(|l| l.trim().strip_prefix("asset inputs:file = "))
        .collect();
    assert_eq!(
        assets, ["@../../../tests/fixtures/textures/checker.png@"; 2],
        "{text}"
    );
    // From the referenced scene.
    assert!(text.contains("def Mesh \"prop_tileShape\""), "{text}");

    // One file, though its name is written in two ways.
    let dir = work_dir("windows_paths_copy");
    let (_, warnings) = convert("windows_paths.ma", &dir, true);
    assert!(warnings.is_empty(), "{warnings:?}");
    let copies = std::fs::read_dir(dir.join("textures")).unwrap().count();
    assert_eq!(copies, 1);
}

#[test]
fn texture_inputs_and_their_scale() {
    let (materials, _) = materials();
    let blinn = &material(&materials, "blinnMat").surface.textures;
    let color = blinn.diffuse_color.as_ref().unwrap();
    assert_eq!(color.output, TextureOutput::Rgb);
    assert_eq!(color.color_space, ColorSpace::Auto);
    // colorGain 0.5 x diffuse 0.8.
    assert_eq!(&color.scale[..3], &[0.4; 3]);
    // outTransparency is 1 - alpha, so opacity is alpha.
    let opacity = blinn.opacity.as_ref().unwrap();
    assert_eq!(
        (opacity.output, opacity.scale, opacity.bias),
        (TextureOutput::A, [1.0; 4], [0.0; 4])
    );
    assert_eq!(blinn.roughness.as_ref().unwrap().output, TextureOutput::R);

    let standard = &material(&materials, "standardMat").surface.textures;
    assert_eq!(standard.diffuse_color.as_ref().unwrap().scale, [0.5; 4]);
    assert_eq!(standard.metallic.as_ref().unwrap().output, TextureOutput::A);
    let normal = standard.normal.as_ref().unwrap();
    assert_eq!(
        (normal.color_space, normal.scale, normal.bias),
        (
            ColorSpace::Raw,
            [2.0, 2.0, 2.0, 1.0],
            [-1.0, -1.0, -1.0, 0.0]
        )
    );
}

#[test]
fn place2d_texture_becomes_wrap_modes_and_a_transform() {
    let (materials, _) = materials();
    let texture: &Texture = material(&materials, "placedMat")
        .surface
        .textures
        .diffuse_color
        .as_ref()
        .unwrap();
    // wrapU off; wrapV on and mirrored.
    assert_eq!(texture.wrap, [Wrap::Clamp, Wrap::Mirror]);
    // repeat (2, 3), offset (0.25, 0), rotateUV 90 about the tile's center:
    // R * (offset - 0.5) + 0.5 = (1, 0.25).
    let UvTransform {
        scale,
        rotation,
        translation,
    } = texture.transform.unwrap();
    assert_eq!((scale, rotation), ([2.0, 3.0], 90.0));
    assert!((translation[0] - 1.0).abs() < 1e-12 && (translation[1] - 0.25).abs() < 1e-12);
}

#[test]
fn unsupported_inputs_and_missing_files_are_warnings() {
    let dir = work_dir("warnings");
    let (text, warnings) = convert("texture_inputs.ma", &dir, false);
    let warnings: Vec<_> = warnings
        .iter()
        .map(|w| w.split_once(".ma: ").unwrap().1)
        .collect();
    assert_eq!(
        warnings,
        vec![
            "material warnMat: c reads ramp warnRamp; only file textures are supported",
            "material warnMat: warnHeight uses bump (height) maps, which UsdPreviewSurface cannot express; skipped",
            "texture textures/missing.png (warnMissing) not found; written as in the scene",
        ]
    );
    // The missing file is still referenced, as written in the scene.
    assert!(
        text.contains("asset inputs:file = @textures/missing.png@"),
        "{text}"
    );
    assert!(text.contains(
        "normal3f inputs:normal.connect = </Looks/standardMat/standardNormal.outputs:rgb>"
    ));
}
