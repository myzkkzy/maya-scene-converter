//! `.usdz` output (#24, ADR 0023): packages are read back with a small zip
//! reader that goes through the central directory.

mod common;

use std::path::{Path, PathBuf};

use msc::{ConvertOptions, OutputFormat};

fn work_dir(name: &str) -> PathBuf {
    let dir = common::out_dir().join("usdz").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn convert(input: &Path, output: &Path, copy_textures: bool) -> Vec<String> {
    let options = ConvertOptions {
        output: Some(output.to_path_buf()),
        format: OutputFormat::Usdz,
        copy_textures,
        ..ConvertOptions::default()
    };
    msc::convert(input, &options).unwrap().warnings
}

/// The files of a package in order. Checks what the usdz specification asks
/// for: no compression, no encryption, and data at multiples of 64 bytes.
fn read_package(path: &Path) -> Vec<(String, Vec<u8>)> {
    let bytes = std::fs::read(path).unwrap();
    let u16_at = |i: usize| usize::from(u16::from_le_bytes(bytes[i..i + 2].try_into().unwrap()));
    let u32_at = |i: usize| u32::from_le_bytes(bytes[i..i + 4].try_into().unwrap()) as usize;
    let end = bytes.len() - 22;
    assert_eq!(&bytes[end..end + 4], b"PK\x05\x06");
    let mut at = u32_at(end + 16);
    assert_eq!(at + u32_at(end + 12), end);
    let mut files = Vec::new();
    for _ in 0..u16_at(end + 10) {
        assert_eq!(&bytes[at..at + 4], b"PK\x01\x02");
        assert_eq!(u16_at(at + 8) & 1, 0, "encrypted");
        assert_eq!(u16_at(at + 10), 0, "compressed");
        let (size, name_len) = (u32_at(at + 24), u16_at(at + 28));
        let name = &bytes[at + 46..at + 46 + name_len];
        let local = u32_at(at + 42);
        assert_eq!(&bytes[local..local + 4], b"PK\x03\x04");
        assert_eq!(&bytes[local + 30..local + 30 + name_len], name);
        let data = local + 30 + u16_at(local + 26) + u16_at(local + 28);
        assert_eq!(data % 64, 0, "not aligned");
        files.push((
            String::from_utf8(name.to_vec()).unwrap(),
            bytes[data..data + size].to_vec(),
        ));
        at += 46 + name_len + u16_at(at + 30) + u16_at(at + 32);
    }
    files
}

#[test]
fn package_holds_the_layer_and_its_textures() {
    let output = work_dir("textured").join("textured_cube.usdz");
    let warnings = convert(&common::fixture("textured_cube.ma"), &output, false);
    assert!(warnings.is_empty(), "{warnings:?}");
    let files = read_package(&output);
    let names: Vec<_> = files.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(names, ["textured_cube.usda", "textures/checker.png"]);
    let text = std::str::from_utf8(&files[0].1).unwrap();
    assert!(text.starts_with("#usda 1.0\n"), "{text}");
    assert!(
        text.contains("asset inputs:file = @./textures/checker.png@"),
        "{text}"
    );
    assert_eq!(
        files[1].1,
        std::fs::read(common::fixture("textures/checker.png")).unwrap()
    );
}

#[test]
fn package_is_the_same_every_time_and_nothing_else_is_written() {
    let dir = work_dir("again");
    let (a, b) = (dir.join("a.usdz"), dir.join("b/a.usdz"));
    let input = common::fixture("textured_cube.ma");
    convert(&input, &a, false);
    let warnings = convert(&input, &b, true);
    assert_eq!(std::fs::read(&a).unwrap(), std::fs::read(&b).unwrap());
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(warnings[0].contains("--copy-textures has no effect"));
    assert!(!dir.join("b/textures").exists());
}

#[test]
fn textures_missing_or_of_other_formats_are_warnings() {
    let dir = work_dir("formats");
    let scene = std::fs::read_to_string(common::fixture("textured_cube.ma")).unwrap();
    assert!(scene.contains("textures/checker.png"));

    let tga = dir.join("tga.ma");
    std::fs::write(&tga, scene.replace("textures/checker.png", "checker.tga")).unwrap();
    std::fs::write(dir.join("checker.tga"), b"not really an image").unwrap();
    let output = dir.join("tga.usdz");
    let warnings = convert(&tga, &output, false);
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(warnings[0].contains("is not a png, jpg, exr or avif file"));
    assert_eq!(read_package(&output)[1].0, "textures/checker.tga");

    let missing = dir.join("missing.ma");
    std::fs::write(
        &missing,
        scene.replace("textures/checker.png", "nowhere_24.png"),
    )
    .unwrap();
    let output = dir.join("missing.usdz");
    let warnings = convert(&missing, &output, false);
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(warnings[0].contains("not found"));
    assert_eq!(read_package(&output).len(), 1);
}
