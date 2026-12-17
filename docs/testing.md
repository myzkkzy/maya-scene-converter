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
- 期待値に Maya の値が必要なとき（animCurve の評価など）は、ユーザーに Maya のある環境で値を出してもらい、出典を書いて docs かテストに残す

## 2. 実データのテスト
実データの .ma / .mb はリポジトリに置かない（[ADR 0008](adr/0008-sample-scenes-outside-repo.md)）。置き場所は `CLAUDE.local.md` に書く。

```powershell
$env:MSC_SAMPLES_DIR = "<CLAUDE.local.md に書いた実データのフォルダ>"
cargo test -- --ignored
```
- `MSC_SAMPLES_DIR` の中の .ma / .mb をすべて変換し、エラーなく終わること、警告の件数を確かめる
- `MSC_SAMPLES_DIR` が無いときはテストを飛ばす（CI では動かない）
- `CLAUDE.local.md` に実データのフォルダが書かれていないときは、Claude は推測せずユーザーに記入を頼む

## 3. 目視の確認（Blender）
- 変換した .usda / .usdz を Blender の「ファイル → インポート → Universal Scene Description」で読み込む
- Blender の場所は `CLAUDE.local.md` に書く（任意）。Blender は自分の Python を同梱しているので、別に Python を入れる必要はない
- 確かめること：形・向き（upAxis）・大きさ（単位）・マテリアルとテクスチャ・スキンの変形・アニメーションの再生
- Blender が使えないときは 1・2 だけで確かめ、PR にその旨を書く
