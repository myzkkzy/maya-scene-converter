# 0022. .mb は .ma と同じコマンドに直して読み、ノード型と値の書き方は公開サンプルから推測する

- 状態：提案
- 日付：2026-12-18

## 状況
#22 で、.mb（[ADR 0003](0003-parse-ma-mb-without-maya.md)）を .ma と同じ Node グラフに流し込む（[ADR 0004](0004-shared-node-graph-for-ma-and-mb.md)）。#21 で IFF のチャンクの木は読めるようになったが、チャンクの中身（ノードの型、属性の値の並び）は Autodesk が公開していない。Maya は無いので（[ADR 0001](0001-rust-single-binary.md)）、.ma と .mb を保存し比べることもできない。同じシーンの .ma と .mb がそろった公開サンプルも見つからなかった（[ADR 0012](0012-verify-mb-with-public-samples.md)、[testing.md](../testing.md)）。

公開サンプル 6 ファイル（Maya 2020〜2026）を調べると、次のことが読み取れた。
- ノードは、フォームタイプがノードの型を表す 4 文字のコード（`XFRM`・`DMSH` など）のフォームで、最初の `CREA` チャンクにフラグ・名前・親の名前・UUID がある。既定のノード名（`skinCluster1`・`tweak1` など）から、コードと型の対応がわかる
- 属性はタグが値の型（`DBLE`・`DBL3`・`FLT2`・`STR ` など）のチャンクで、中身は「属性名 + NUL + フラグ 1 バイト +（フラグに `0x08` があれば要素数 4 バイト）+ 値」
- 接続は `CONS` リストの `CWFL`（フラグ・出力側・入力側）、`select -ne` は `SLCT`
- メッシュの形は `MESH` チャンク 1 つにまとまっていて、頂点・辺・面・UV の並びが .ma の `.vt`・`.ed`・`.fc`（polyFaces）・`.uvst` と対応する

## 決定
- **.ma のコマンドに直す**：.mb のチャンクを、.ma の解析結果と同じコマンド（createNode・setAttr・connectAttr・select・currentUnit・fileInfo・requires・relationship）に直し、.ma と同じ組み立て（`scene::from_ma`）で Node グラフを作る。`MESH` は `.vt`・`.ed`・`.fc`・`.uvst` の setAttr に、スキンのウェイトのような要素ごとの値は `.wl[i].w[j]` の setAttr に直す
- **ノード型の対応表**：型のコードと型の名前の対応は、公開サンプルで既定のノード名から確かめたものだけを表に書く（camera・mesh・transform・joint・skinCluster・tweak・dagPose・objectSet・groupId・groupParts・lambert・file・place2dTexture・shadingEngine・materialInfo など 29 種）。表に無いコードのノードは、警告して型の無いノード（`mb:<コード>`）として残す。名前から型を推測しない
- **値の書き方**：公開サンプルで確かめたチャンクの型（`FLGS`・`DBLE`・`CMPD`・`DBL2`〜`DBL4`・`FLT2`・`FLT3`・`STR `・`STR#`・`I32#`・`MATR`・`MESH`）だけを読む。ほかの型（`ATTR`（addAttr）・`NRBC`（NURBS カーブ）・`CMP#`・`MATR` の xform・メタデータなど）は、種類ごとに件数を数えて警告し、読み飛ばす
- **推測した部分**：
  - `CREA` のフラグ：`0x80` が無ければ親の名前が続く、`0x01` が `-s`（共有ノード）
  - `MESH` の辺：始点の最上位ビットがハードエッジ
  - `MESH` の面：辺の番号の最上位ビットが逆向き、`0x40000000` が面の最後
  - `MESH` で、公開サンプルでは 0 だった値（UV セットの前・UV セットごと・最後のいくつか）が 0 でなければ、その先は読まずに警告する（法線・カラー・クリースなどと考えられる）
- 警告のうち、コマンドから出るものは `line N` の代わりにチャンクの位置（`offset 0x...`）で示す

## 理由
- .ma と同じコマンドに直せば、M1〜M4 で作ったメッシュ・マテリアル・スキン・アニメーションの組み立てをそのまま使え、.ma と .mb で結果が食い違いにくい
- 確かめていない型の対応を推測で入れると、間違ったときに気付きにくい。警告して型の無いノードとして残せば、何が読めなかったかがわかる
- 公開サンプルで読めたものが、確かめられる範囲のすべてである（[ADR 0012](0012-verify-mb-with-public-samples.md)）

## 影響
- 公開サンプルに無いノード型（animCurve・blinn・phong・standardSurface・bump2d・プラグインのノードなど）は、.mb ではまだ変換されない。アニメーション付きの .mb や、lambert 以外のマテリアルは、確かめられる公開サンプルが見つかったら表に足す
- 4 バイト幅（Maya 2013 以前）の .mb の中身は確かめていない
- 推測した部分は、別の公開サンプルで食い違いが見つかれば直す
