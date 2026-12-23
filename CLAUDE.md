# CLAUDE.md

Maya のシーン（.ma / .mb）を、Maya なしで USD に変換する CLI ツール `msc`（Rust 製の単一実行ファイル）。

## 最初に読むもの
1. `CLAUDE.local.md`：この PC のローカル設定（cargo・Blender のパス、samples の置き場所、出力先）。**無い、または必要な項目が空なら、パスを推測せずユーザーに記入を頼む**（テンプレートは `CLAUDE.local.example.md`）
2. [docs/README.md](docs/README.md)：ドキュメントの目次
3. 作業する issue と、そこに書かれた docs / ADR

## 守ること
- Maya・Python・OpenUSD に実行時も検証時も依存しない（[ADR 0001](docs/adr/0001-rust-single-binary.md)、[0002](docs/adr/0002-write-usda-without-openusd.md)、[0009](docs/adr/0009-no-python-in-verification.md)）
- GitHub flow と Conventional Commits に従う。main へ直接コミットしない。PR のマージはユーザーが行うか、ユーザーが許可したときに Claude がスカッシュマージする。タグ付けはユーザーが行う（[docs/development-workflow.md](docs/development-workflow.md)、[ADR 0016](docs/adr/0016-claude-merges-with-permission.md)）
- PR の前に `cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test` を通す。Rust の版は `rust-toolchain.toml` で固定している（[ADR 0013](docs/adr/0013-pin-rust-toolchain.md)）
- ローカルのパスは `CLAUDE.local.md` にだけ書く。docs・コード・コミット・issue・PR には書かない
- 動作確認用のシーンは `samples/`（git 管理外）に置き、コミットしない。.mb は公開サンプルで確かめ、ダウンロードの前にユーザーに確認する（[ADR 0008](docs/adr/0008-sample-scenes-outside-repo.md)、[0012](docs/adr/0012-verify-mb-with-public-samples.md)）
- 技術的な決めごとを増やす・変えるときは ADR を追加し、ユーザーに確認する
- ドキュメントとコミットの要約は日本語（`README.md` だけは英語。日本語版の `README.ja.md` と同時に直す）、コード内の識別子とコメントは英語
