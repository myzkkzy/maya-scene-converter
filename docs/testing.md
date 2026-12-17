# テスト

Maya・Python・OpenUSD を使わずに確かめる（[ADR 0009](adr/0009-no-python-in-verification.md)）。確かめ方は 3 段階。

| 段階 | 何で | いつ | リポジトリに置くか |
|---|---|---|---|
| 1. 単体・結合テスト | `cargo test` と手書きの fixture | いつも（CI でも） | 置く |
| 2. 実データのテスト | `cargo test -- --ignored` と `MSC_SAMPLES_DIR` | 機能を足したとき・PR の前 | 置かない |
| 3. 目視の確認 | Blender で USD を読み込む | 見た目に関わる変更のとき | 置かない |

## 1. 単体・結合テスト
- 各モジュールの単体テストは同じファイルの `#[cfg(test)] mod tests` に書く
- 結合テストは `tests/` に置き、`tests/fixtures/` の .ma を変換して結果を確かめる
- fixture は**手書きの最小の .ma**。1 つのファイルで 1 つのことを確かめる（例：`cube.ma`、`cube_two_materials.ma`、`two_joints_skin.ma`、`anim_tangents.ma`）
- 確かめること：点の数・面の数・UV・法線・行列・ウェイト合計＝1・指定フレームの値
- 書き出した .usda はテストの中で読み直し、構文（括弧の対応・型名・配列の長さ・参照先のパスの存在）を確かめる
- Maya が無いため、Maya で評価した値は期待値にできない。animCurve の評価などは Autodesk のドキュメントに書かれた計算式から手で求めた値を期待値にし、出典をテストのコメントに書く。計算式がわからないときは推測せずユーザーに相談する

## 2. 実データのテスト
動作確認用のシーンは、リポジトリ直下の `samples/` に置く。`samples/` は `.gitignore` で除外していて、コミットしない（[ADR 0008](adr/0008-sample-scenes-outside-repo.md)）。

| フォルダ | 中身 | 用意する人 |
|---|---|---|
| `samples/ma/` | ユーザーが用意した .ma（公開できない） | ユーザー |
| `samples/public/` | 公開サンプル（.mb など。下の一覧） | 一覧を見てダウンロード（Claude はダウンロードの前に確認する） |

ユーザーが用意できるのは .ma だけで、.mb は公開サンプルで確かめる（[ADR 0012](adr/0012-verify-mb-with-public-samples.md)）。置き場所を変えるときは `CLAUDE.local.md` に書く。

```powershell
$env:MSC_SAMPLES_DIR = "samples"
cargo test -- --ignored
```
- `MSC_SAMPLES_DIR` の中の .ma / .mb を（サブフォルダも含めて）すべて変換し、エラーなく終わること、警告の件数を確かめる
- 変換結果は `out/`（git 管理外）に書き出す
- `MSC_SAMPLES_DIR` が無いときはテストを飛ばす（CI では動かない）
- `CLAUDE.local.md` が無い、または samples の場所が書かれていないときは、Claude は推測せずユーザーに記入を頼む
- `samples/ma/` のファイル名や内容は、issue・PR・コミットに書かない

### 公開サンプルの一覧
.mb（と、同じシーンの .ma）を確かめるために使う公開サンプル。ファイルはコミットせず、ここに入手元を書く。追加するときはライセンスを確かめ、ユーザーの承認を得てからダウンロードする。

| ファイル名 | 形式 | 内容 | Maya のバージョン | 入手元 | ライセンス |
|---|---|---|---|---|---|
| （まだ無し。[#21](https://github.com/myzkkzy/maya-scene-converter/issues/21) で探す） | | | | | |

## 3. 目視の確認（Blender）
- 変換した .usda / .usdz を Blender の「ファイル → インポート → Universal Scene Description」で読み込む
- Blender の場所は `CLAUDE.local.md` に書く（任意）。Blender は自分の Python を同梱しているので、別に Python を入れる必要はない
- 確かめること：形・向き（upAxis）・大きさ（単位）・マテリアルとテクスチャ・スキンの変形・アニメーションの再生
- Blender が使えないときは 1・2 だけで確かめ、PR にその旨を書く
