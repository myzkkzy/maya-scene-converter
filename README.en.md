<!-- English version of README.md. Change both together. -->
# maya-scene-converter

[日本語](README.md) | English

`msc` is a command-line tool that converts Maya scenes (.ma / .mb) to USD without Maya. It is a single executable and needs no other software or libraries.

```powershell
.\msc.exe character.ma    # writes character.usda next to it
```

- [What it converts](#what-it-converts) / [What it does not convert](#what-it-does-not-convert)
- [Installation](#installation)
- [Preparing the scene in Maya](#preparing-the-scene-in-maya)
- [Usage](#usage) / [Options](#options)
- [Troubleshooting](#troubleshooting)
- [For developers](#for-developers)

## What it converts

| Kind | What is converted |
|---|---|
| Meshes | Vertices, faces (quads and polygons are kept; only faces with holes are split into triangles), UV sets, and normals computed from hard and soft edges |
| Hierarchy | Groups that have meshes or joints below them, with their translation, rotation and scale |
| Materials | lambert, blinn, phong, standardSurface and aiStandardSurface, as UsdPreviewSurface. Per-face assignments work too |
| Textures | Images of file nodes and tangent-space normal maps, with repeat, offset and rotation |
| Skinning | Joints and skinCluster weights |
| Animation | Translation, rotation and scale keys of joints and transforms, written as one value per frame |
| References | Scenes referenced with `file -r`, and the changes made to them in the referencing scene (.ma scenes only) |
| Scene settings | Unit of length, frame rate and up axis (Y / Z) |

The output is `.usda` (text) or `.usdz` (a single file that includes the textures).

**We recommend .ma.** The .mb format is not public, and only part of it can be read. For now, animation keys, materials such as blinn, phong and standardSurface, and references are not converted from .mb files.

## What it does not convert

The following are skipped or replaced by something close, with a warning, and the conversion goes on.

- **Meshes with construction history whose shape is not in the file**: only Maya can compute the shape, so they are not written (see [Preparing the scene in Maya](#preparing-the-scene-in-maya))
- **Deformers other than skinCluster**: blend shapes, lattices and so on are ignored, and the undeformed shape is written
- **Motion from constraints, IK and expressions**: only keyed motion is converted
- **NURBS, curves, cameras and lights**
- **Shaders that are not in the table above**: they become a grey material
- **Textures other than file nodes** (ramp, checker and so on) **and height bump maps**
- **Locked normals**: normals are computed from hard and soft edges instead
- **UDIM textures**: the file name is written as it is

The results have not been compared with the scenes opened in Maya. Check how important data looks in the software you load it into.

## Installation

`msc` runs on Windows and Linux (both 64-bit, x86-64) and on macOS (Apple silicon). The first release, v0.1.0, is only for Windows; Linux and macOS are included from the next release.

### Windows

1. Download the latest zip with `windows` in its name from [Releases](https://github.com/myzkkzy/maya-scene-converter/releases) and extract it
2. Put `msc.exe` in a folder of your choice
   - The file is not signed, so Windows (SmartScreen) may show a warning the first time you run it
3. Open that folder in PowerShell and check that it runs

```powershell
.\msc.exe --version
```

To call it as `msc` from any folder, add the folder that holds `msc.exe` to the `PATH` environment variable. The examples below assume that you have done so. If not, read `msc` as `.\msc.exe`.

### Linux

It runs on any distribution, whatever versions of the libraries are installed.

1. Download the latest zip with `linux` in its name from [Releases](https://github.com/myzkkzy/maya-scene-converter/releases) and extract it
2. Put the `msc` file from the zip in a folder on your `PATH`, such as `~/.local/bin`
3. Check that it runs

```bash
msc --version
```

If it says `Permission denied`, make it executable with `chmod +x msc`. In the examples below, write paths such as `out\hero.usda` with `/`, as in `out/hero.usda`.

### macOS

It is built for macOS 11 or later, but has only been checked on macOS 26. It is only for Apple silicon (M1 or later) and does not run on Intel Macs.

1. Download the latest zip with `apple-darwin` in its name from [Releases](https://github.com/myzkkzy/maya-scene-converter/releases) and extract it
2. Open the extracted folder in Terminal and check that it runs

```bash
./msc --version
```

The file is not signed and notarized by Apple, so macOS blocks it the first time. If that happens, open **Privacy & Security** in **System Settings**, click **Open Anyway** next to `msc` near the bottom, and run it again (see [Apple's description](https://support.apple.com/en-us/102445)).

To call it as `msc`, move it to a folder on your `PATH`, such as `/usr/local/bin`. As on Linux, write the paths in the examples below with `/`.

### Building from source

Install [Rust](https://rustup.rs/) and Git, then run the following. It creates `target\release\msc.exe` (`target/release/msc` on Linux and macOS).

```powershell
git clone https://github.com/myzkkzy/maya-scene-converter.git
cd maya-scene-converter
cargo build --release
```

To build an executable on Linux that also runs on other computers, run the following instead of the last line. It creates `target/x86_64-unknown-linux-musl/release/msc`.

```bash
rustup target add x86_64-unknown-linux-musl
cargo build --release --target x86_64-unknown-linux-musl
```

## Preparing the scene in Maya

If you can save the scene again yourself, these steps make the conversion more reliable.

- Delete the construction history. For skinned meshes, delete only the non-deformer history, so that the skin is kept
- Bake anything moved by constraints or IK to keys on the joints or transforms
- Save as Maya ASCII (.ma)

## Usage

### Converting one scene

```powershell
msc scene.ma                    # writes scene.usda next to scene.ma
msc scene.ma -o out\hero.usda   # choose the folder and the file name
msc scene.ma -o out/            # writes scene.usda to the folder out (created if needed)
msc scene.ma --copy-textures    # also copies the textures to a textures folder
msc scene.ma --format usdz      # writes scene.usdz with the textures inside
```

A USD file with the same name in the output folder is overwritten. (A different image that is already in the `textures` folder is kept, and the copy gets a number.) Put paths that contain spaces in `"` quotes.

To hand the result to another folder or PC, use `--copy-textures` or `--format usdz`. Without either, the USD file refers to the textures in their original place.

USD allows only PNG, JPEG, EXR and AVIF images in usdz files. Others, such as TGA and TIFF, are included with a warning, but some software does not show them. In that case use `--copy-textures`, or convert the images to PNG or another allowed format.

### Converting a folder

```powershell
msc scenes -o out               # converts every .ma / .mb in scenes
msc scenes -o out --recursive   # includes subfolders
```

If one scene fails, the others are still converted, and a list of the results is shown at the end. When a folder holds a .ma and a .mb with the same name, the output of the .mb is named `<name>_mb.usda`.

### Choosing the animation range

```powershell
msc walk.ma --frame-range 1:24  # only frames 1 to 24
msc walk.ma --no-anim           # no animation
```

Without `--frame-range`, the playback range saved in the scene is used.

## Options

| Option | Meaning |
|---|---|
| `-o`, `--output <path>` | Output file (`.usda` or `.usdz`) or folder. End the path of a new folder with `/`. The default is next to the input |
| `--format <format>` | `usda` (default) or `usdz` |
| `--recursive` | When converting a folder, include its subfolders |
| `--frame-range <start:end>` | Range of frames to write the animation for |
| `--no-anim` | Do not write animation |
| `--no-skin` | Do not write joints and weights (meshes keep their undeformed shape) |
| `--copy-textures` | Copy the textures to a `textures` folder next to the output (not needed for usdz) |
| `-v`, `--verbose` | Show a detailed log (`-vv` and `-vvv` show more) |
| `-h`, `--help` | Show the help |
| `-V`, `--version` | Show the version |

The exit code is 0 on success (also with warnings), 1 when a conversion fails and 2 for wrong options.

## Troubleshooting

Whatever could not be converted is shown on lines that start with `WARN`.

| Part of the warning | Cause and what to do |
|---|---|
| `construction history (...), which is not evaluated` | The mesh has history and its shape is not in the file. Delete the history in Maya and save again |
| `no vertices or faces in the file` | The shape of the mesh is not in the file. Delete the history in Maya and save again |
| `texture ... not found` | The image was not found. Put it in the folder of the scene (or in `sourceimages`) and convert again |
| `reference ... not found` | The referenced scene was not found. Put it in the folder of the referencing scene and convert again |
| `shader type ... is not supported; using grey` | The shader is not supported. Replace it with standardSurface or similar in Maya, or set up the material after loading |
| `skipped unsupported command` | A command that the conversion does not use was skipped. You can ignore it if the result looks right |

If that does not help, open an [issue](https://github.com/myzkkzy/maya-scene-converter/issues) with the output of `-v`. The output contains file paths and node names, so check that you can make them public before posting.

## For developers

The design, tests and workflow are described in [docs/README.md](docs/README.md), and the plans in [docs/roadmap.md](docs/roadmap.md) (both in Japanese).

## License

[MIT](LICENSE). The released zip also contains the licenses of the libraries that are built in.

Maya is a trademark of Autodesk, Inc. This tool is not affiliated with Autodesk.
