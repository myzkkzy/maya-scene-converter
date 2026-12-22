# テスト

Maya・Python・OpenUSD を使わずに確かめる（[ADR 0009](adr/0009-no-python-in-verification.md)）。確かめ方は 3 段階。

| 段階 | 何で | いつ | リポジトリに置くか |
|---|---|---|---|
| 1. 単体・結合テスト | `cargo test` と手書きの fixture | いつも（CI でも） | 置く |
| 2. 実データのテスト | `cargo test -- --ignored` と `MSC_SAMPLES_DIR` | 機能を足したとき・PR の前 | 置かない |
| 3. 目視の確認 | Blender で USD を読み込む | 見た目に関わる変更のとき | 置かない |

## 1. 単体・結合テスト
- 各モジュールの単体テストは同じファイルの `#[cfg(test)] mod tests` に書く
- 結合テストは `tests/` に置き、`tests/fixtures/` の .ma を変換して結果を確かめる。共通の処理（fixture・samples・out のパス、シーンの列挙）は `tests/common/mod.rs` にある
- fixture は**手書きの最小の .ma**。1 つのファイルで 1 つのことを確かめる（例：`anim_tangents.ma`）
- 確かめること：点の数・面の数・UV・法線・行列・ウェイト合計＝1・指定フレームの値
- 書き出した .usda はテストの中で読み直し、構文（括弧の対応・型名・配列の長さ・参照先のパスの存在）を確かめる
- Maya が無いため、Maya で評価した値は期待値にできない。animCurve の評価などは Autodesk のドキュメントに書かれた計算式（Autodesk の AnimX など）から手で求めた値を期待値にし、出典をテストのコメントに書く。計算式がわからないときは推測せずユーザーに相談する（相談して推測で決めたものは ADR に書く。例：[ADR 0021](adr/0021-anim-curve-evaluation.md)）

### 今ある fixture
| ファイル | 内容 |
|---|---|
| `empty.ma` | DAG ノードの無いシーン |
| `cube.ma` | ヒストリーの無い 1×1×1 のキューブ（頂点 8・ハードエッジ 12・四角形 6・UV 14、initialShadingGroup に割り当て） |
| `cube_two_materials.ma` | `cube.ma` のキューブに、面ごとに 2 つのマテリアル（面 0〜2 が `red`、3〜5 が `blue`）を割り当てたもの |
| `shaders.ma` | シェーダーごとの三角形 6 つ（lambert・blinn・phong・standardSurface・aiStandardSurface、対応していない surfaceShader） |
| `textured_cube.ma` | `cube.ma` のキューブに、色が file テクスチャ（`textures/checker.png`、2×2 リピート）の lambert を割り当てたもの |
| `texture_inputs.ma` | file テクスチャをシェーダーのいろいろな入力につないだ三角形 4 つ（色・透明度・ラフネス・メタリック・法線マップ・place2dTexture、警告になるもの） |
| `textures/checker.png` | 上の 2 つが使う 64×64 のチェッカー柄の画像（Blender で作成） |
| `two_joints_skin.ma` | グループ `character` の下の joint 2 本と、それにスキンした四角形 2 枚のメッシュ（bindPreMatrix はすべての回転が 0 の姿勢、ファイルの姿勢は joint1 を Z 30°。ウェイトは Maya と同じ `.wl[0:5].w` の形で、x = 0 が joint1、x = 2 が半々、x = 4 が joint2） |
| `two_joints_anim.ma` | `two_joints_skin.ma` にアニメーションを足したもの（キーはフレーム 1〜25、再生範囲は 1〜30。linear：joint2 の rotateZ 0→90、character の translateX 0→24、変わらない translateY、焼き込まない joint1 の visibility） |
| `anim_tangents.ma` | つながっていない animCurve 18 個（接線の種類・weighted・保存された接線の単位・pre / post infinity ごとに 1 つ）。期待値は tests/anim.rs で計算式から求める |
| `plane.ma` | 2×2 分割の平面（頂点 9・ソフトエッジ 12・四角形 4・UV 9） |
| `uv_sets.ma` | UV セットが 2 つ（`map1`・`lightmap`）ある四角形 1 枚 |
| `face_with_hole.ma` | 四角い穴が 1 つある面 1 枚（頂点 8・ハードエッジ 8、面積 12） |
| `reference_prop.ma` | 参照される側。グループ `prop` の下の四角形 1 枚と、赤い lambert |
| `reference_scene.ma` | `reference_prop.ma` を 2 回参照するシーン。`a` は編集で移動、`b` はシーンのグループの下に移し、シーンのカーブで動かし、青い lambert に差し替える |
| `windows_paths.ma` | 別の Windows の PC のパスで `reference_prop.ma` と `textures/checker.png` を指す四角形 2 枚（ドライブ名・`\` 区切り・大文字と小文字の違い。ADR 0028） |

### fixture の書き方
- 1 行目は `//Maya ASCII <版> scene`、`//Name: <ファイル名>`、`//Codeset: 65001`（UTF-8）とし、手書きであることをコメントに書く
- `requires maya "<版>";` と `currentUnit` を書き、最後の行は `// End of <ファイル名>` にする
- メッシュのある fixture には、Y-up の標準カメラ `top`（transform と camera）を最初に置く（無いと upAxis の警告が出る。ADR 0017）
- 改行は LF（`.gitattributes`）。実データから中身を写さない（ADR 0008）
- これらは `tests/fixtures.rs` が確かめる

### 敵対的なテスト
壊れたシーンでも、強制終了せずに、正しい USD か理由のわかるエラーで終わること（[ADR 0027](adr/0027-damaged-scenes.md)）を確かめる。`cargo test` に含まれる。

| ファイル | 内容 |
|---|---|
| `tests/adversarial.rs` | わざと作った 1 つずつの壊れ方（循環・大きすぎる番号・`nan`・深い階層・自分を参照するリファレンスなど）、書き方だけが違う同じシーンの比較、危ない出力先、壊れた .mb |
| `tests/fuzz.rs` | fixture と、テストの中で作る .mb を、乱数で壊して変換する。乱数は種（seed）だけで決まる |

- 変換は子プロセスで行い、メモリ（1 GiB）と時間に上限を付ける。スタックやメモリの不足、終わらない変換も、ふつうのテストの失敗として表示される（`tests/common/attack.rs`）
- 書き出した .usda は `tests/common/usda.rs` で読み直し、名前の重なり・参照先・番号の範囲・配列の長さ・有限の数を確かめる
- .mb は `tests/common/binary.rs` でテストの中に作る（.mb のファイルはリポジトリに置かない。ADR 0012）
- 不具合を直すときは、それを起こすシーンを `tests/adversarial.rs` に足す

ふだんは種 0〜599 だけを試す。読み込みや変換を大きく変えたときは、多くの種で試す（1 万件で 30 秒ほど）。失敗すると種が表示されるので、その種だけでもう一度試せる。

```powershell
$env:MSC_FUZZ_SEEDS = "0..10000"
cargo test --test fuzz
```
- `MSC_FUZZ_SCENES` にフォルダを指定すると、fixture の代わりにその中のシーンを壊す（例：`samples/public`）

## 2. 実データのテスト
動作確認用のシーンは、リポジトリ直下の `samples/` に置く。`samples/` は `.gitignore` で除外していて、コミットしない（[ADR 0008](adr/0008-sample-scenes-outside-repo.md)）。

| フォルダ | 中身 | 用意する人 |
|---|---|---|
| `samples/ma/` | ユーザーが用意した .ma（公開できない） | ユーザー |
| `samples/public/` | 公開サンプル（.mb など。下の一覧） | 一覧を見てダウンロード（Claude はダウンロードの前に確認する） |

ユーザーが用意できるのは .ma だけで、.mb は公開サンプルで確かめる（[ADR 0012](adr/0012-verify-mb-with-public-samples.md)）。置き場所を変えるときは `CLAUDE.local.md` に書く。

```powershell
$env:MSC_SAMPLES_DIR = "samples"
cargo test --test samples -- --ignored --nocapture
```
- `MSC_SAMPLES_DIR`（相対パスはリポジトリ直下から）の中の .ma / .mb を、サブフォルダも含めてすべて変換する（`tests/samples.rs`）
- シーンごとに ok（警告の件数）・FAILED を表示する。FAILED が 1 件でもあればテストは失敗する
- 変換結果は `out/`（git 管理外）に、samples と同じフォルダ構成で書き出す（例：`samples/ma/a.ma` → `out/samples/ma/a.usda`）
- 実データの .ma は Shift_JIS（`//Codeset: 932`）のことがある。読み込むときに UTF-8 に変換する（[ADR 0014](adr/0014-utf8-internally.md)）
- `MSC_SAMPLES_DIR` が無いときはテストを飛ばす（CI では動かない）
- `CLAUDE.local.md` が無い、または samples の場所が書かれていないときは、Claude は推測せずユーザーに記入を頼む
- `samples/ma/` のファイル名や内容は、issue・PR・コミットに書かない

### 公開サンプルの一覧
.mb（と、同じシーンの .ma）を確かめるために使う公開サンプル。ファイルはコミットせず、ここに入手元を書く。追加するときはライセンスを確かめ、ユーザーの承認を得てからダウンロードする。

| ファイル名 | 形式 | 内容 | Maya のバージョン | 入手元 | ライセンス |
|---|---|---|---|---|---|
| `maya-usd/rig.anim.mb` | .mb（FOR8） | joint 3 本（それぞれコントローラーの transform の下）にスキンした立方体（メッシュのデータあり：8 頂点・6 面・UV 1 セット）と NURBS カーブ 3 つ（371 チャンク） | 2020 | [Autodesk/maya-usd v0.38.0](https://github.com/Autodesk/maya-usd/tree/v0.38.0/test/testSamples/switchVariants) | Apache-2.0 |
| `maya-usd/rig.layout.mb` | .mb（FOR8） | 上と同じリグのレイアウト用。立方体は polyCube のヒストリーから作られ、形のデータは無い（306 チャンク） | 2020 | 同上 | Apache-2.0 |
| `MayaMbParser/sphere.mb` | .mb（FOR8） | polySphere のヒストリーで作った球。形のデータは無い（211 チャンク） | 2025 | [yamahigashi/MayaMbParser v0.4.0](https://github.com/yamahigashi/MayaMbParser/tree/v0.4.0/crates/maya-mb/tests/fixtures) | MIT |
| `MayaMbParser/skin.mb` | .mb（FOR8） | joint 4 本にスキンした polySphere の球。形のデータは無い（349 チャンク、時間の単位は ntscf） | 2020 | 同上 | MIT |
| `MayaMbParser/connected_file_owner_delete.mb` | .mb（FOR8） | lambert と file テクスチャを付けた polyPlane 2 枚。形のデータは無い（313 チャンク） | 2026 | 同上 | MIT |
| `MayaMbParser/file_owner_delete.mb` | .mb（FOR8） | file ノード 2 つだけのシーン（199 チャンク） | 2026 | 同上 | MIT |
| `pyblish-starter/animation.ma` | .ma | リグ（`cube_rig.ma`。リポジトリには無い）を参照し、コントローラーをカーブで動かすシーン。リファレンスの編集 10 件 | 2015 | [pyblish/pyblish-starter 0.2.2](https://github.com/pyblish/pyblish-starter/tree/0.2.2/examples/maya/scenes) | MIT |
| `pyblish-starter/rig.ma` | .ma | 参照した立方体（モデルは置いていない）を joint 1 本で変形するリグ。上のシーンのリグの別の版で、一番上のグループの名前が違う | 2015 | 同上 | MIT |

- `samples/public/` の下に、入手元ごとのフォルダ（`maya-usd/`・`MayaMbParser/`・`pyblish-starter/`）を作って置く。URL のタグの `tree` を `raw` に変え、ファイル名を足したものがダウンロードの URL
- 同じシーンの .ma が公開されているものは見つからなかった
- 内容は、[#22](https://github.com/myzkkzy/maya-scene-converter/issues/22) で Node グラフにして確かめた。「形のデータは無い」メッシュは、.ma と同じくヒストリーを評価しないので変換されない（[ADR 0006](adr/0006-construction-history-not-evaluated.md)）
- SHA-256：`rig.anim.mb` a3650849…、`rig.layout.mb` 4da6f75a…、`sphere.mb` 9cedb2fb…、`skin.mb` 898dc101…、`connected_file_owner_delete.mb` 69c5752a…、`file_owner_delete.mb` b193a81d…、`animation.ma` b1f729cb…、`rig.ma` 63d67eef…（先頭 8 桁）
- `pyblish-starter/` は、リファレンス（[ADR 0024](adr/0024-expand-references.md)）を確かめるためのもの。`rig.ma` を `public/cube_rig/v001/cube_rig.ma` に写し、グループの名前 `rig_GRP` を `cubeRig_GRP` に変えると、編集 10 件のうち 9 件が適用される（残りはモデルのメッシュへの接続）

```powershell
$env:MSC_SAMPLES_DIR = "samples/public"
cargo test --test samples scan_all_mb_samples -- --ignored --nocapture
```
- .mb のチャンクを最後まで読めるか、Node グラフにノードが `CREA` チャンクの数だけ・接続が `CWFL` チャンクの数だけでき、知らないノード型が無いかを確かめる（`tests/samples.rs` の `scan_all_mb_samples`）。どれかに外れたシーンがあれば失敗する

## 3. 目視の確認（Blender）
- 変換した .usda / .usdz を Blender の「ファイル → インポート → Universal Scene Description」で読み込む
- Blender の場所は `CLAUDE.local.md` に書く（任意）。Blender は自分の Python を同梱しているので、別に Python を入れる必要はない
- 確かめること：形・向き（upAxis）・大きさ（単位）・マテリアルとテクスチャ・スキンの変形・アニメーションの再生
- Blender が使えないときは 1・2 だけで確かめ、PR にその旨を書く
