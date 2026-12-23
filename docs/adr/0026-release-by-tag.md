# 0026. リリースは Cargo.toml と同じ版のタグで行い、リリースノートはコミットから作る

- 状態：採用（zip の名前は [ADR 0031](0031-zip-names.md)、リリースノートの作り方は [ADR 0032](0032-bilingual-release-notes.md) で置き換え）
- 日付：2026-12-22

## 状況
#28 で、タグを付けると `msc.exe` が GitHub Releases に上がるようにする。タグ付けはユーザーが行う（[ADR 0016](0016-claude-merges-with-permission.md)）。

## 決定
- **版**：`Cargo.toml` の `version` を先に PR で上げ、main のそのコミットにタグ `v<version>` を付ける。タグが `Cargo.toml` と違うとき・main に無いコミットのときは、ワークフローを失敗させて公開しない
- **試しのリリース**：`0.1.0-rc.1` のように `-` の付く版は、GitHub の prerelease として公開する
- **zip**：`msc-<版>-<ターゲット>.zip`（[ADR 0010](0010-tool-name-msc.md)）。ターゲットは `x86_64-pc-windows-msvc` と、v0.1.0 の次から `x86_64-unknown-linux-musl` と `aarch64-apple-darwin`（[ADR 0030](0030-macos-apple-silicon-only.md)）。`msc.exe`（Linux と macOS は `msc`）・`README.md`（英語）・`README.ja.md`（日本語）・`LICENSE`・`THIRD-PARTY-LICENSES.txt`（組み込んだ crate のライセンス）・`RUST-STD-LICENSES.html`（Rust の標準ライブラリのライセンス）を入れる。Linux の zip には、組み込まれる musl の著作権表示 `MUSL-LICENSE.txt` も入れる。ライセンスのファイルが無い crate があれば失敗させる
- **リリースノート**：前のタグからのコミットのうち、`feat`・`fix`・`perf` と互換性のない変更を並べる。正式版では rc のタグを飛ばし、前の正式版からの変更をすべて載せる
- **道具**：ノートとライセンスの一覧は `scripts/` の bash スクリプトで作る
- **確認**：リリースに関わるファイルを変える PR と手動実行では、公開の手前まで（ビルド・zip・ノート）を動かす。書き込み権限は、タグのときだけ動く公開のジョブにだけ与える

## 理由
- 版がずれた実行ファイルや、マージしていないコードを公開しないで済む
- PR はスカッシュマージで 1 コミットになり、タイトルが Conventional Commits の形なので（[ADR 0011](0011-github-flow-and-conventional-commits.md)）、コミットの 1 行目だけでノートになる
- git-cliff・cargo-about・cargo-dist でもできるが、必要な処理は短いスクリプトで足り、版を管理する道具を増やさずに済む

## 影響
- 実行ファイルには署名をしない。ダウンロードした `msc.exe` を初めて実行すると、Windows の SmartScreen の警告が出ることがある
