# アーキテクチャ

## データの流れ
```
 .ma ──(ma/ レキサー・パーサー)──┐
                                  ├─> scene::NodeGraph ──(build/)──> scene::model ──(usd/)──> .usda / .usdz
 .mb ──(mb/ IFF リーダー)───────┘     ノード・属性・接続         Mesh・Material
                                                                   Skeleton・Skin・Anim
```
- .ma と .mb は、どちらも同じ **Node グラフ**（Maya の依存グラフをそのまま写したもの）に流し込む。そこから先の変換は共通（[ADR 0004](adr/0004-shared-node-graph-for-ma-and-mb.md)）
- **build/** が Node グラフを DCC に依存しないモデル（Mesh・Material など）に組み立てる
- **usd/** はモデルだけを見て書き出す。Maya の知識は usd/ に持ち込まない

## モジュール構成
```
src/
  main.rs            CLI（clap）。引数を解釈して変換を呼び、結果と警告を表示する
  lib.rs             変換の入口 convert(input, options) -> Report
  batch.rs           フォルダの一括変換 convert_folder（#25）
  scene/
    graph.rs         Node グラフ：ノード（名前・型・親・属性・追加属性）と接続、名前・DAG パスでの検索
    attr.rs          属性パス（.wl[3].w[1] など）と値の型（.ma・.mb で共通）、長い属性名 → 短い属性名
    from_ma.rs       .ma のコマンドを Maya と同じ順番で適用して Node グラフを作る
    from_mb.rs       .mb のチャンクを .ma のコマンドに直し、from_ma で Node グラフを作る（#22）
    references.rs    file -r の参照先を読み、名前空間を付けて同じグラフに入れる。reference ノードの編集を適用する（#26、ADR 0024）
    model.rs         Hierarchy・Transform（ローカル・ワールド行列）・Mesh・Material（割り当て）・Units・Texture・Skeleton・Skin・Animation
  ma/
    encoding.rs      //Codeset: に従って UTF-8 に変換（ADR 0014）
    lexer.rs         MEL のトークン化（文字列の + 連結・( ) 囲みを含む）、文の区切り
    command.rs       コマンドの型（Command・SetAttr）。値の型は scene/attr.rs
    parser.rs        createNode / setAttr / connectAttr / parent / file などをコマンドの型へ。Node グラフへの組み立ては scene/from_ma.rs
  mb/
    iff.rs           IFF チャンク（FOR4/FOR8、LIS4/LIS8、CAT4/CAT8）の木（#21）
    header.rs        HEAD フォーム：Maya のバージョン・単位・fileInfo・requires（#21）
    reader.rs        チャンク → .ma のコマンド（ノード型の対応表、属性の値、MESH、接続）（#22、ADR 0022）
  build/
    dag.rs           transform 階層・ローカル行列（t, r, ro, s, sh, rp, rpt, sp, spt, ra、joint の jo・is）・ワールド行列
    mesh.rs          頂点・面・UV・法線（ハード・ソフトエッジから計算）。デフォーマーの付いたメッシュは Orig の形を使う
    triangulate.rs   穴のある面の三角形分割
    shading.rs       shadingEngine とオブジェクト全体・面ごとの割り当て、シェーダー → UsdPreviewSurface の値
    texture.rs       シェーダーにつながる file・place2dTexture・bump2d → テクスチャ
    skin.rs          joint 階層 → Skeleton（bindTransforms・restTransforms）・SkelRoot の位置（ADR 0020）、skinCluster のウェイト
    anim.rs          animCurve の評価（#18）とフレームごとの焼き込み（#19）
    units.rs         currentUnit（長さ・時間）・upAxis（top カメラの位置から。ADR 0017）
  usd/
    layer.rs         USD のレイヤー・prim・属性・値（Maya を知らない）
    name.rs          prim 名を USD の識別子に直す（ADR 0015）
    scene.rs         モデル（階層・メッシュ・マテリアル）→ レイヤー
    writer.rs        .usda の書き出し
    usdz.rs          usdz パッケージ（無圧縮 zip、64 バイト境界。ADR 0023）
  find_files.rs      シーンに書かれたテクスチャ・参照先のファイルを探す（ADR 0019・0028）
  texture_files.rs   テクスチャのパスを、出力先からの相対パスにする・コピーする（ADR 0019）・usdz に入れるものを決める（ADR 0023）
  report.rs          警告・エラーの集計
tests/
  fixtures/          手書きの最小 .ma
  adversarial.rs     わざと壊したシーンのテスト（ADR 0027）
  fuzz.rs            シーンをでたらめに壊すテスト
  *.rs               そのほかの結合テスト
```

## Maya と USD の対応表
| Maya | USD |
|---|---|
| transform | `Xform`（`xformOp:transform` の行列 1 本）。メッシュか joint を下に持つものだけ書く |
| mesh | `Mesh`：points / faceVertexCounts / faceVertexIndices / extent、`subdivisionScheme = "none"`、`doubleSided` |
| 穴のある面（polyFaces の `h`） | 三角形に分割する（USD の面は穴を持てない） |
| デフォーマー（skinCluster など）の付いたメッシュ | 入力をたどった先の Orig（intermediate）メッシュの形を使う |
| UV セット | `primvars:st`（faceVarying、`primvars:st:indices` 付き）、2 つめ以降は `primvars:st1`… |
| 法線 | `normals`（faceVarying）。ハード・ソフトエッジから計算する（ロックされた法線は未対応で警告） |
| shadingEngine（オブジェクト全体） | Mesh の `material:binding`。マテリアルは `Looks` スコープの `Material`（ADR 0018） |
| shadingEngine（面ごと：`instObjGroups[i].objectGroups[k]` と `.gcl` のコンポーネント） | `GeomSubset`（familyName=materialBind）＋ `material:binding` |
| lambert / blinn / phong / standardSurface / aiStandardSurface | `Material` ＋ `UsdPreviewSurface`（下の表。そのほかのシェーダーは灰色にして警告） |
| file ＋ place2dTexture（＋ bump2d の法線マップ） | `UsdUVTexture` ＋ `UsdPrimvarReader_float2`（＋ `UsdTransform2d`）（下の「テクスチャ」） |
| joint 階層 | ルート joint ごとに `Skeleton`（joints / bindTransforms / restTransforms）。スキンするメッシュとの共通の親を `SkelRoot` にする（ADR 0020） |
| skinCluster | Mesh に `SkelBindingAPI`：`skel:skeleton`、`primvars:skel:jointIndices` / `jointWeights`（vertex、elementSize＝1 頂点の最大影響数）、`primvars:skel:geomBindTransform`（`.gm`）。下の「スキン」 |
| joint のアニメーション | `SkelAnimation`（translations / rotations / scales）をフレームごとに。Skeleton の子 `Animation` に置き、`skel:animationSource` で結ぶ |
| ほかの transform のアニメーション | `xformOp:transform`（行列）の timeSamples をフレームごとに |
| currentUnit linear | `metersPerUnit`（cm → 0.01）。値は変換しない |
| currentUnit time | `timeCodesPerSecond` と `framesPerSecond`（film → 24、ntsc → 30、`29.97df` → 29.97 など） |
| upAxis | `upAxis`（シーンに保存されないため、`top` カメラの位置から決める。ADR 0017） |

### シェーダー → UsdPreviewSurface

各 `Material` に `Shader "PreviewSurface"`（`info:id = "UsdPreviewSurface"`）を 1 つ置き、`outputs:surface` をつなぐ。値は Maya の属性の値（つながっていない値）。テクスチャがつながる入力は、下の「テクスチャ」のとおり。

| UsdPreviewSurface | lambert | blinn | phong | standardSurface / aiStandardSurface |
|---|---|---|---|---|
| `diffuseColor` | `color` × `diffuse` | lambert と同じ | lambert と同じ | `baseColor` × `base` |
| `emissiveColor` | `incandescence` | lambert と同じ | lambert と同じ | `emissionColor` × `emission` |
| `opacity` | 1 − `transparency` の平均 | lambert と同じ | lambert と同じ | `opacity` の平均 |
| `useSpecularWorkflow` | 1 | 1 | 1 | 0 |
| `specularColor` | 黒（ハイライトなし） | `specularColor` | `specularColor` | 黒（使わない） |
| `roughness` | 0.5（ハイライトが無いので効かない） | `eccentricity` | (2 / (`cosinePower` + 2))^(1/4) | `specularRoughness` |
| `metallic` | 0 | 0 | 0 | `metalness` |
| `ior` | 1.5 | 1.5 | 1.5 | `specularIOR` |
| `clearcoat` | 0 | 0 | 0 | `coat` |

- 色は Maya の属性の値をそのまま書く（Maya のカラーマネジメントのレンダリング空間＝リニア）
- 既定値は Maya のノードリファレンスに従う（lambert の `color` 0.5・`diffuse` 0.8、blinn の `eccentricity` 0.3、phong の `cosinePower` 20、`specularColor` 0.5、standardSurface の `base` 1.0・`baseColor` 0.8、aiStandardSurface の `base` 0.8・`baseColor` 1.0）
- 属性は短い名前（`.c`、`.bc`）と長い名前（`.color`、`.baseColor`）の両方を読む。aiStandardSurface は Arnold の名前（`.base_color`）も読む（.ma での書き方を Maya で確かめていないため）
- shadingEngine に `surfaceShader` が無い `initialShadingGroup` は、既定値の lambert（Maya の `lambert1`）にする
- 上の表に無いシェーダー（surfaceShader・ramp・phongE・layeredShader など）と、シェーダーの無い shadingEngine は、灰色（lambert の既定値と同じ `diffuseColor` 0.4、ハイライトなし）にして警告する
- 読み込む側によって `opacity` の扱いが違う。Blender は 1 未満の一定の `opacity` を Transmission（1 − opacity）として読む

### テクスチャ

シェーダーの入力に file ノードがつながっているとき、`Material` の中に UsdUVTexture を置き、UsdPreviewSurface の入力をそれにつなぐ（入力の値も残す）。

| シェーダーの入力 | UsdPreviewSurface | 掛けるもの |
|---|---|---|
| lambert 系の `color`、standardSurface 系の `baseColor` | `diffuseColor` | lambert 系は `diffuse`、standardSurface 系は `base` |
| lambert 系の `incandescence`、standardSurface 系の `emissionColor` | `emissiveColor` | standardSurface 系は `emission` |
| blinn・phong の `specularColor` | `specularColor` | |
| standardSurface 系の `metalness` | `metallic` | |
| blinn の `eccentricity`、standardSurface 系の `specularRoughness` | `roughness` | |
| lambert 系の `transparency`、standardSurface 系の `opacity` | `opacity` | lambert 系は 1 − 値 |
| `normalCamera` ← bump2d（`bumpInterp` = 1：接空間の法線マップ） | `normal` | scale 2・bias −1（[0, 1] → [−1, 1]）、`sourceColorSpace = "raw"` |

- **出力**：`outColor` は色の入力に `rgb`、1 つの値の入力に `r` でつなぐ。`outColorR/G/B` は `r`・`g`・`b`、`outAlpha` は `a`。`outTransparency` は 1 − `a` として扱う
- **scale・bias**：file の `colorGain`・`colorOffset`（アルファは `alphaGain`・`alphaOffset`）に、上の表の「掛けるもの」を掛けた値
- **`sourceColorSpace`**：file の `colorSpace` に `raw`・`linear`・`ACEScg` を含めば `raw`、`sRGB` を含めば `sRGB`、どちらでもない・設定されていなければ `auto`（8 ビットの画像は sRGB とみなされる）
- **UV**：`UsdPrimvarReader_float2`（`varname = "st"`、1 つめの UV セット）から読む。Maya の uvChooser（2 つめ以降の UV セットを使う設定）には対応しない
- **place2dTexture**：`wrapU/V` と `mirrorU/V` を `wrapS/T`（`repeat`・`mirror`、wrap しないときは `clamp`）にする。`repeatUV`・`offset`・`rotateUV` は UsdTransform2d にする。Maya は UV をリピート・オフセットしたあと、タイルの中心（0.5, 0.5）で回すとして、`scale` = `repeatUV`、`rotation` = `rotateUV`、`translation` = R(`offset` − 0.5) + 0.5 にする（回す向きと順番は Maya で確かめていない）。`coverage`・`translateFrame`・`rotateFrame` は使わず、既定値でなければ警告する
- **ファイルの探し方**：書かれたとおりのパス、次にパスの後ろの部分（長いほうから）で、シーンのフォルダとその上のフォルダ、それぞれの `sourceimages/` を探す。大文字と小文字の違いは OS の扱いに任せる。リファレンスも同じ（[ADR 0028](adr/0028-find-files-of-other-computers.md)）
- **ファイルのパス**：出力先からの相対パスにする。`--copy-textures` では出力先の `textures/` にコピーする（ADR 0019）
- **対応しないもの（警告して入力の値を使う）**：file 以外のテクスチャ（ramp・checker・layeredTexture など）、bump2d の高さのバンプ（`bumpInterp` = 0）とオブジェクト空間の法線マップ、bump2d 以外の `normalCamera`。UDIM（`uvTilingMode`）は警告して、ファイル名のまま書く


### スキン

skinCluster で変形するメッシュに、UsdSkel の `SkelBindingAPI` を付ける。

- **影響ジョイント**：skinCluster の `matrix[i]` につながるノードが、ウェイトの `i` 番目の影響。メッシュは、影響をいちばん多く含む Skeleton に関連付ける（`rel skel:skeleton`）。その Skeleton に無い影響（別の Skeleton の joint、joint 以外の transform）のウェイトは捨てて警告する
- **ウェイト**：`weightList[v].weights[i]`。Maya は `.wl[0:n].w` に「点ごとにウェイトの数、続けて `影響の番号 ウェイト` の組」の形で書く（`.wl[v].w[i]` の形も読む）
- **`jointIndices` / `jointWeights`**：`interpolation = "vertex"`、`elementSize` はメッシュの中で 1 頂点がもつ影響の数の最大。点ごとにウェイトの大きい順に並べ、足りない分は番号 0・ウェイト 0 で埋める。番号は Skeleton の `joints` の順（`skel:joints` は書かない）
- **正規化**：点ごとに合計が 1 になるように割る（Maya の `normalizeWeights` の設定によらない）。ウェイトの無い点はルート joint に付けて警告する
- **`geomBindTransform`**：skinCluster の `geomMatrix`（バインドしたときのメッシュのワールド行列）
- メッシュの形は、変形前の Orig メッシュ（ADR 0006）。2 つ以上の skinCluster が重なるときは、メッシュに近いものだけを使って警告する


### アニメーションカーブ

`animCurveTL` / `TA` / `TU` / `TT` を、任意のフレームで評価する（[ADR 0021](adr/0021-anim-curve-evaluation.md)）。評価した値は、1 フレームごとに USD の時間サンプルにする（[ADR 0005](adr/0005-bake-animation-per-frame.md)、#19）。

- キーの間は、weighted でなければ Hermite 曲線、weighted なら接線の 1/3 にハンドルを置いた Bezier 曲線。out 接線が step・stepnext なら値を保つ・次の値に跳ぶ
- 接線：fixed は保存された値、auto 系は AnimX の式、spline・linear・flat・clamped・plateau は推測した式
- pre / post infinity：constant・linear・cycle・cycle with offset・oscillate
- 時刻はフレーム、値はシーンの単位（角度は `currentUnit -a` の単位）。保存された接線は秒と内部単位とみなして直す
- 焼き込むもの：transform・joint の translate・rotate・scale につながったカーブ。ほかの属性（visibility など）や、transform 以外のノードを動かすカーブは警告して書かない
- フレーム：`--frame-range` の範囲。指定が無ければ再生範囲（`sceneConfigurationScriptNode` に保存された `playbackOptions` の `-min` / `-max`）、それも無ければそれらのカーブのキーの範囲。開始から 1 フレームごとに焼き込み、`startTimeCode` / `endTimeCode` も書く。再生範囲が読めなければ警告してキーの範囲を使う。カーブが 1 本も無ければ何も書かない
- 値が変わらないもの（行列、SkelAnimation の translations・rotations・scales）は時間サンプルにせず、1 つの値で書く

### .mb の IFF チャンク
.mb は、フォームタイプが `Maya` のグループチャンク 1 つでできている。ビッグエンディアン。

| 幅 | グループのタグ | チャンクの見出し | 境界合わせ |
|---|---|---|---|
| 4 | `FOR4` `LIS4` `CAT4` | タグ 4 バイト、サイズ 4 バイト | 4 バイト |
| 8（Maya 2014 以降） | `FOR8` `LIS8` `CAT8` | タグ 4 バイト、未使用 4 バイト、サイズ 8 バイト | 8 バイト |

- グループのデータは、フォームタイプ 4 バイトと子のチャンク。グループの後に詰め物は無い
- データのチャンクは、データの先頭から数えて境界合わせの倍数まで詰め物が入る（最後のチャンクは無くてもよい）
- グループからはみ出すチャンクがあれば、警告してそのグループの残りを飛ばし、次へ進む。ファイルが途中で切れていれば、警告して読めるところまで読む
- 最初のフォーム `HEAD`：`VERS`（バージョン）・`CHNG`（保存日時）・`LUNI` / `AUNI` / `TUNI`（`currentUnit` の単位）・`FINF`（fileInfo）・`PLUG`（requires）。文字列は NUL で終わる
- 公開サンプルでは 8 バイト幅だけを確かめた。4 バイト幅は組み立てたバイト列のテストだけ

### .mb のノード・属性・接続
.mb のチャンクを .ma と同じコマンドに直し、.ma と同じ組み立てで Node グラフを作る（[ADR 0022](adr/0022-read-mb-as-ma-commands.md)）。チャンクの中身は公開されていないので、公開サンプルから読み取った書き方に従う。

| チャンク | 中身 | .ma のコマンド |
|---|---|---|
| `HEAD` の `LUNI` / `AUNI` / `TUNI`・`FINF`・`PLUG` | 単位・fileInfo・プラグイン | `currentUnit`・`fileInfo`・`requires` |
| ノードのフォーム（`XFRM`・`DMSH` …）と `CREA` | フラグ 1 バイト、名前、親の名前（フラグに `0x80` が無いとき）、UUID 16 バイト | `createNode <型> -n <名前> [-p <親>] [-s]` |
| `SLCT` のフォームと `SLCT` | 既定のノードの名前（`:time1` など） | `select -ne` |
| `DBLE`・`CMPD` / `DBL2`〜`DBL4` / `FLT2`・`FLT3` / `STR ` / `STR#` / `I32#` / `MATR` | 属性名、フラグ 1 バイト、（フラグに `0x08` があれば）要素数 4 バイト、値 | `setAttr`（数値・double3 など・float2 など・string・stringArray・Int32Array・matrix） |
| `FLGS` | 属性名、フラグ、要素数 | `setAttr -s` |
| `MESH` | 頂点・辺・面・UV セット | `setAttr .vt` / `.ed` / `.fc`（polyFaces）/ `.uvst` |
| `CONS` の `CONN` の `CWFL` / `RELA` | フラグ（`0x01` が `-na`）、出力側、入力側 / 種類・ノード・プラグ | `connectAttr` / `relationship` |

- ノードの型は、フォームタイプの 4 文字のコードから表で引く（`XFRM` transform、`DMSH` mesh、`JOIN` joint、`FSCL` skinCluster、`RLAM` lambert、`RTFT` file、`SHAD` shadingEngine など 29 種。`src/mb/reader.rs` の `NODE_TYPES`）。表は公開サンプルの既定のノード名から作った。表に無いコードは警告し、型の無いノード（`mb:<コード>`）にする
- 要素ごとに値を持つ配列の属性（スキンのウェイト `.wl[0:381].w`）は、要素ごとに「件数 4 バイト +（番号 4 バイト・double）× 件数」
- `MESH`：頂点（float の数、`x y z` の並び）、辺（int の数、`始点 | ハード, 終点` の並び。始点の最上位ビットがハードエッジ）、面（数、面を回る辺の番号。最上位ビットが逆向き、`0x40000000` が面の最後）、UV セット（名前、`u v` の並び、面の角ごとの UV 番号）。公開サンプルで 0 だった部分が 0 でなければ、その先（法線・カラーなど）は警告して読まない
- 読まないチャンク（`ATTR`（addAttr）・`NRBC`（NURBS カーブ）・`CMP#`・`MATR` の xform・メタデータ・知らない型）と、中身が想定と違うチャンクは、読み飛ばして変換を続ける。警告は種類ごとに 1 件にまとめ、件数・属性名（知らない型のノードならノード名。8 個まで）・最初の位置を示す。`-v` では、チャンクごとにタグ・位置・ノード名・属性名を出す
- 警告の位置は `line N` の代わりに `offset 0x...`（チャンクの位置）で示す
- 公開サンプルに無いノード型（animCurve・blinn・phong・standardSurface など）は、まだ変換されない

### リファレンス
`file -r` で参照した .ma / .mb を、名前空間を付けて同じ Node グラフに展開する（[ADR 0024](adr/0024-expand-references.md)）。

- 参照元で加えた変更（`reference` ノードの `.ed`）のうち、親の付け替え・属性の追加・setAttr・接続・切断を適用する。`<reference ノード>.phl[n]` への接続は、それが指す参照先のプラグへの接続に置き換える
- 見つからない・読めない・アンロードされている参照は、警告して飛ばす。適用できない編集は件数を警告する
- 参照先の中の警告は、先頭にファイル名を付ける（`prop.ma: line 37: ...`）
- 単位は参照元のものを使う。単位の違う参照先は、値を換算せずに警告する
- .mb のシーンが持つ参照は展開しない

## CLI
```
msc <入力.ma|.mb|フォルダ> [-o <出力先>] [--format usda|usdz] [--recursive]
    [--frame-range <開始>:<終了>] [--no-anim] [--no-skin] [--copy-textures] [-v]
```
| オプション | 意味 | issue |
|---|---|---|
| `-o` | 出力ファイル、またはフォルダ（既にあるか、`/` で終わるもの。`<入力名>.usda` か `.usdz` を書く）。省略時は入力と同じ場所で拡張子を変える。出力先のフォルダが無ければ作る。入力と同じファイルと、`--format` に合わない拡張子（無いものも）は拒む | [#12](https://github.com/myzkkzy/maya-scene-converter/issues/12) |
| `--format` | `usda`（既定）か `usdz`。usdz は `<出力名>.usda` とテクスチャ（`textures/<名前>`）を 1 つにまとめる（ADR 0023） | [#24](https://github.com/myzkkzy/maya-scene-converter/issues/24) |
| `--recursive` | フォルダの中のサブフォルダも変換 | [#25](https://github.com/myzkkzy/maya-scene-converter/issues/25) |
| `--frame-range` | 焼き込むフレーム範囲。省略時は再生範囲 | [#20](https://github.com/myzkkzy/maya-scene-converter/issues/20) |
| `--no-anim` / `--no-skin` | アニメーション・スキンを出力しない。`--no-skin` では Skeleton とウェイトを書かず、メッシュは変形前の形になる。joint は、下にメッシュがあるものだけ `Xform` として書く | [#20](https://github.com/myzkkzy/maya-scene-converter/issues/20) / [#17](https://github.com/myzkkzy/maya-scene-converter/issues/17) |
| `--copy-textures` | テクスチャを出力先の `textures/` にコピーし、`./textures/<名前>` で参照（ADR 0019）。usdz では無視 | [#15](https://github.com/myzkkzy/maya-scene-converter/issues/15) |
| `-v` | 詳しいログ | [#12](https://github.com/myzkkzy/maya-scene-converter/issues/12) |

- 終了コード：成功（警告ありも含む）0、失敗 1（一括変換で 1 つでも失敗があれば 1）、引数の誤り 2（clap の既定）
- 標準出力には書き出したファイルのパス、標準エラーには警告（`WARN`）・ログ（`-v` 以上）・エラーを出す
- **フォルダの一括変換**：入力がフォルダなら、中の .ma / .mb を名前の順にすべて変換する（サブフォルダは `--recursive` のときだけ。フォルダへのリンクはたどらない）
  - 出力先は、`-o` のフォルダ（無ければ作る。省略時は入力と同じ場所）に、入力と同じフォルダ構成で書く。`-o` が既にあるファイルか `.usda` / `.usdz` で終わる名前ならエラー
  - 同じフォルダに同じ名前の .ma と .mb があれば、.mb は `<名前>_mb.usda` にする
  - 1 つが失敗しても続ける。最後に、シーンごとの `ok` / `warning`（警告の件数）/ `FAILED`（理由）と合計を標準エラーに出す
  - `--copy-textures` では、同じフォルダに書くシーンどうしで `textures/` の名前が重ならないようにする
  - 変換するシーンが 1 つも無ければエラー
- ヘルプ・ログ・エラーメッセージは英語（コード内の文字列と同じ扱い）
- 対応していないノード（NURBS・デフォーマー・コンストレイントなど）は警告して飛ばし、変換は続ける
- **壊れたシーン**：使えない数（`nan` など）は無視し、壊れたメッシュは飛ばして警告する。階層の深さ・インスタンス・リファレンス・フレームの数には上限がある（[ADR 0027](adr/0027-damaged-scenes.md)）

## 制約
- **.mb は非公開のバイナリ形式**。主要な構造は読めるが、Maya のバージョンや属性によって読めないものがある。.ma を主な対象とし、.mb で読めなかった属性は警告する（[ADR 0003](adr/0003-parse-ma-mb-without-maya.md)）
- **コンストラクションヒストリーは評価しない**。ヒストリーが残っていて形がファイルに入っていないメッシュは警告して飛ばす（[ADR 0006](adr/0006-construction-history-not-evaluated.md)）
- **アニメーションは焼き込む**。カーブの形（接線）は USD に残らない（[ADR 0005](adr/0005-bake-animation-per-frame.md)）
- 変換結果を Maya で読み直して確かめることはできない。Blender などで確かめる（[testing.md](testing.md)）
