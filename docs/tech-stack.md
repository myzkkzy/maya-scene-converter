# 技術スタック

## 前提となる条件
- Maya がない環境で動く（[ADR 0003](adr/0003-parse-ma-mb-without-maya.md)）
- 実行時に追加のライブラリ・ランタイム（Python・.NET・VC++ 再頒布パッケージなど）が要らない、単一の実行ファイル（[ADR 0001](adr/0001-rust-single-binary.md)）
- 出力は USD（[ADR 0002](adr/0002-write-usda-without-openusd.md)）
- Windows・Linux・macOS で動く（v0.1.0 は Windows だけ。[ADR 0007](adr/0007-windows-first.md)）

## 言語・ツールチェーン
| 項目 | 選択 |
|---|---|
| 言語 | Rust 1.100.1（[rust-toolchain.toml](../rust-toolchain.toml) で固定。ローカルと CI で同じ版を使う。[ADR 0013](adr/0013-pin-rust-toolchain.md)）、edition 2024 |
| ビルド | cargo |
| Windows のターゲット | `x86_64-pc-windows-msvc`。`.cargo/config.toml` で `-C target-feature=+crt-static` を指定し、VC++ ランタイムも静的リンクする |
| Linux のターゲット | `x86_64-unknown-linux-musl`（完全な静的リンク。同じく `+crt-static` を指定する）。Rust に付いてくる musl を組み込むので、zip にその著作権表示（[licenses/](../licenses/)）を入れる |
| macOS のターゲット | `aarch64-apple-darwin` と `x86_64-apple-darwin`。`lipo` で 1 つの実行ファイルにまとめる（[ADR 0029](adr/0029-macos-universal-unsigned.md)）。C ライブラリは macOS のものを使う |
| 書式・静的解析 | rustfmt、clippy（警告はエラー扱い） |
| CI | GitHub Actions |

## crate
すべてコンパイル時に実行ファイルへ取り込まれ、実行時の依存にはならない。新しい crate を足すときはユーザーに確認する。

| crate | 用途 | 使い始める issue |
|---|---|---|
| `clap`（derive） | CLI の引数 | [#3](https://github.com/myzkkzy/maya-scene-converter/issues/3) |
| `anyhow` | アプリ側のエラー | [#3](https://github.com/myzkkzy/maya-scene-converter/issues/3) |
| `thiserror` | ライブラリ側のエラー型 | [#3](https://github.com/myzkkzy/maya-scene-converter/issues/3) |
| `log` / `env_logger` | ログ・警告 | [#3](https://github.com/myzkkzy/maya-scene-converter/issues/3) |
| `glam` | 行列・ベクトル・クォータニオン（f64 版を使う） | [#9](https://github.com/myzkkzy/maya-scene-converter/issues/9) |
| `encoding_rs` | .ma を `//Codeset:` に従って UTF-8 に変換（Shift_JIS など。[ADR 0014](adr/0014-utf8-internally.md)） | [#7](https://github.com/myzkkzy/maya-scene-converter/issues/7) |

テスト用（dev-dependencies）：`pretty_assertions`、`tempfile`

## 使わないもの
| 使わないもの | 理由 |
|---|---|
| Maya / mayapy / Maya API | Maya のない環境で動かすため（[ADR 0003](adr/0003-parse-ma-mb-without-maya.md)） |
| OpenUSD（C++ / Python） | ビルドが重く、単一バイナリにしにくい。.usda は自前で書ける（[ADR 0002](adr/0002-write-usda-without-openusd.md)） |
| FBX SDK | 出力が USD のため不要。ライセンス上も同梱しにくい |
| `zip` crate | usdz に要るのは無圧縮の書き出しだけなので、自前で書く（[ADR 0023](adr/0023-usdz-package.md)） |
| Python（実行時・検証時とも） | 実行環境に依存させないため（[ADR 0009](adr/0009-no-python-in-verification.md)） |

## 検討して選ばなかった言語
| 言語 | 選ばなかった理由 |
|---|---|
| Go | 単一バイナリにはできるが、バイナリ解析と大量の数値処理を型で守りながら書くには Rust のほうが向く |
| C++ | 単一バイナリにできるが、依存の管理とビルドの手間が大きい |
| Python ＋ PyInstaller | 配布サイズが大きく起動が遅い。実際は Python ランタイムを同梱しているだけ |
