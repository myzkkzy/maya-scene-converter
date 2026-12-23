# 開発ワークフロー

[ADR 0011](adr/0011-github-flow-and-conventional-commits.md) で決めた GitHub flow と Conventional Commits に従う。

## GitHub flow
1. **issue を用意する**：作業はすべて issue から始める。無ければ作り、マイルストーンとラベルを付ける（[roadmap.md](roadmap.md)）
2. **main からブランチを切る**：`<type>/<issue番号>-<短い名前>`
   - 例：`feat/7-ma-lexer`、`fix/30-uv-flip`、`docs/1-initial-scaffold`、`ci/4-windows-ci`
   - type は下の Conventional Commits の type と同じ
3. **コミットしてこまめに push する**
4. **早めに PR を出す**：作業中は Draft。本文に `Closes #番号`、マイルストーンを付ける
5. **CI を通し、レビューを受ける**
6. **マージする**：スカッシュマージし、マージ後にブランチを消す。マージするのはユーザーか、ユーザーが許可したときの Claude（[ADR 0016](adr/0016-claude-merges-with-permission.md)）。**許可の無い PR は Claude はマージしない**
7. **リリースする**：main のコミットにタグ `vX.Y.Z` を付けると、リリースのワークフローが動く（[#28](https://github.com/myzkkzy/maya-scene-converter/issues/28)）。タグを付けるのはユーザー

main は常にビルドとテストが通る状態に保つ。main へ直接コミットしない。develop・release ブランチは作らない。

## Conventional Commits
[Conventional Commits 1.0.0](https://www.conventionalcommits.org/ja/v1.0.0/) に従う。

```
<type>(<scope>)!: <要約>

<本文（任意）>

<フッター（任意）>
```

| type | 使うとき |
|---|---|
| `feat` | 機能の追加 |
| `fix` | バグの修正 |
| `docs` | ドキュメントだけの変更 |
| `test` | テストだけの追加・変更 |
| `refactor` | 振る舞いを変えないコードの整理 |
| `perf` | 性能の改善 |
| `build` | Cargo.toml・ビルド設定 |
| `ci` | GitHub Actions |
| `chore` | そのほか（.gitignore など） |
| `revert` | 取り消し |

- **scope**：`ma` `mb` `scene` `mesh` `material` `skin` `anim` `usd` `cli` `ci` `docs`（ラベルの `area: *` とそろえる）。複数にまたがるときは省略してよい
- **要約**：日本語、「〜する」の形、句点なし、72 文字以内
- **破壊的変更**（CLI のオプションや出力の構造を変える）：type の後ろに `!`、フッターに `BREAKING CHANGE: <内容>`
- **フッター**：`Closes [#12](https://github.com/myzkkzy/maya-scene-converter/issues/12)`、`Refs [#7](https://github.com/myzkkzy/maya-scene-converter/issues/7)`
- 例：
  - `feat(ma): setAttr の polyFaces を読む`
  - `fix(mesh): UV の V 方向が反転するのを直す`
  - `feat(cli)!: --out を -o に変える`

PR はスカッシュマージするので、**PR のタイトルも Conventional Commits の形にする**（main の履歴は 1 PR＝1 コミット）。

## バージョン
SemVer に従う。`feat` → minor、`fix` → patch、破壊的変更 → major（1.0.0 までは minor を上げる）。Cargo.toml の `version` とタグを一致させる。試しのリリースは `0.1.0-rc.1` のように書く。

## リリース
[ADR 0026](adr/0026-release-by-tag.md) に従う。
1. `Cargo.toml` の `version` を上げる PR を出してマージする（`cargo build` で `Cargo.lock` も更新する）。タイトルは `build: バージョンを <版> に上げる`
   - 変更の一覧を `release-notes/<版>.en.md`（英語）と `release-notes/<版>.ja.md`（日本語）に書く（[ADR 0032](adr/0032-bilingual-release-notes.md)）。日本語の下書きは `scripts/release-notes.sh --draft <版>` で作れる
2. main の CI が通ったら、ユーザーがそのコミットにタグを付けて push する

   ```powershell
   git switch main
   git pull
   git tag v0.1.0-rc.1
   git push origin v0.1.0-rc.1
   ```
3. `release.yml` が zip とリリースノートを作り、GitHub Releases に公開する。`-` の付く版は prerelease になる
4. 公開された zip をダウンロードして、`msc.exe` で変換できることを確かめる

公開せずに確かめるときは、Actions の Release を手動で実行する（zip とノートが artifact に残る）。

## Rust のバージョン
- 使う Rust の版は [rust-toolchain.toml](../rust-toolchain.toml) で固定する（[ADR 0013](adr/0013-pin-rust-toolchain.md)）。リポジトリの中で `cargo` を実行すると、rustup がこの版を自動で使う（無ければインストールする）
- CI も同じファイルの版をインストールし、版が一致しないと失敗する

### Rust のバージョンを上げる
新しい stable が出たら（おおむね 6 週間ごと）、まとめて上げる。
1. issue を作り、`build/<issue番号>-rust-<版>` のブランチを切る
2. `rustup check` などで最新の stable の版を確かめ、`rust-toolchain.toml` の `channel` を書き換える
3. `cargo fmt --check` / `cargo clippy --all-targets -- -D warnings` / `cargo test` を通す。新しい clippy の警告は、このブランチで直す
4. Rust に付いてくる musl（Linux 版に組み込まれる C ライブラリ）の版が変わると、リリースのワークフローが失敗する。そのときは `licenses/` の musl の著作権表示を新しい版のものに替える
5. `docs/tech-stack.md` の版を書き換え、`build: Rust を <版> に上げる` で PR を出す

## 改行コード
- リポジトリの [.gitattributes](../.gitattributes) で、テキストファイルの改行を **LF** にそろえる（`.bat` `.cmd` `.ps1` だけ CRLF）。`core.autocrlf` の設定に関係なく、作業ツリーも LF になる
- `.mb`・`.usdc`・`.usdz`・画像などはバイナリとして扱い、変換しない
- 新しい種類のファイルを足すときは、必要なら `.gitattributes` に追記する
- `.gitattributes` を変えたときは `git add --renormalize .` で既存のファイルを正規化する
- `samples/` の .ma は git 管理外なので、CRLF のこともある。**パーサーは LF と CRLF の両方を読めるようにする**

## PR を出す前のチェック
```
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```
実データでのテスト（`cargo test -- --ignored`）は [testing.md](testing.md) を参照。

## CI
| ワークフロー | 動くとき | 内容 | issue |
|---|---|---|---|
| `ci.yml` | PR・main への push | windows-latest・ubuntu-latest・macos-latest（Apple Silicon）で fmt / clippy / test / release ビルドと、実行ファイルが単体で動くこと（Linux は、ほかに何も入っていないコンテナで動かす） | [#4](https://github.com/myzkkzy/maya-scene-converter/issues/4)、[#29](https://github.com/myzkkzy/maya-scene-converter/issues/29)、[#30](https://github.com/myzkkzy/maya-scene-converter/issues/30) |
| `release.yml` | `v*` タグ | Windows 用・Linux 用・macOS 用の実行ファイルをそれぞれ zip にし、リリースノートを付けて GitHub Releases に公開（関係するファイルを変える PR と手動実行では、公開せずに zip とノートだけを作る） | [#28](https://github.com/myzkkzy/maya-scene-converter/issues/28)、[#29](https://github.com/myzkkzy/maya-scene-converter/issues/29)、[#30](https://github.com/myzkkzy/maya-scene-converter/issues/30) |

### Linux 版を手元の Windows で作る
C のコードを使っていないので、Rust に付いてくるリンカーだけで作れる。WSL があれば、そのまま動かして確かめられる。

```powershell
rustup target add x86_64-unknown-linux-musl
$env:CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_LINKER = 'rust-lld'
cargo rustc --release --target x86_64-unknown-linux-musl --bin msc -- -C linker-flavor=ld.lld
```

## ADR
技術的な決めごと（使う技術・形式・方針）を増やす・変えるときは [adr/](adr/README.md) に ADR を追加する。既存の ADR は書き換えず、新しい ADR で「置き換え」とする。

## Claude の作業手順
1. `CLAUDE.local.md` を読む。無い、または必要なパスが空のときは、推測せずにユーザーに記入を頼む
2. 担当する issue を読み、そこに書かれた docs と ADR を読む
3. main を最新にしてブランチを切る
4. 実装とテストを書く。テストの方針は [testing.md](testing.md)
5. PR を出す前のチェックを通す
6. 決めごとが増えたら ADR を追加する。docs（architecture.md の対応表など）も更新する
7. コミットして push し、PR を出す。ユーザーがマージを許可したら、最新のコミットで CI が通っていることを確かめてスカッシュマージし、ブランチを消す

### Claude がユーザーに確認すること
- Maya の仕様（属性の意味・計算の順番など）が docs に無く、確かめようがないとき
- 実データでしか確かめられないのに、`samples/` に必要なシーンが無いとき（ユーザーに .ma を用意してもらう）
- 公開サンプルをダウンロードするとき（ファイル名・入手元・サイズ・ライセンスを伝えて、毎回承認を得る）
- ADR を追加・変更するとき
- 新しい crate を足すとき
- リポジトリの設定を変えるとき、タグを付けてリリースするとき
- PR をマージするとき（許可を得てからマージする）
- issue の範囲を超える変更が必要になったとき

### Claude が書かないもの
- ローカルのパス（docs・コード・コミット・issue・PR のどこにも）
- `samples/ma/` の中身（ファイル名・キャラクター名など）。公開される場所（issue・PR・コミット）に書く必要があるときは、ユーザーに確認する
