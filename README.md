# maya-scene-converter

Maya のシーン（.ma / .mb）を、Maya なしで USD に変換するコマンドラインツール `msc` です。`msc.exe` 1 つだけで動き、ほかのソフトやライブラリは要りません。

```powershell
.\msc.exe character.ma    # 同じ場所に character.usda ができる
```

- [できること](#できること) / [できないこと](#できないこと)
- [インストール](#インストール)
- [Maya での準備](#maya-での準備)
- [使い方](#使い方) / [オプション](#オプション)
- [ほかのソフトで読み込む](#ほかのソフトで読み込む)
- [うまくいかないとき](#うまくいかないとき)
- [開発者向け](#開発者向け)

## できること

| 種類 | 変換するもの |
|---|---|
| メッシュ | 頂点・面（四角形や多角形のまま。穴のある面だけ三角形に分割）、UV セット、ハード・ソフトエッジから計算した法線 |
| 階層 | メッシュかジョイントを下に持つグループと、その移動・回転・スケール |
| マテリアル | lambert・blinn・phong・standardSurface・aiStandardSurface を UsdPreviewSurface に変換。面ごとの割り当ても可 |
| テクスチャ | file ノードの画像と、接空間の法線マップ。リピート・オフセット・回転 |
| スキン | ジョイントと、skinCluster のウェイト |
| アニメーション | ジョイントとトランスフォームの移動・回転・スケールのキー。1 フレームごとの値にする |
| リファレンス | `file -r` で参照したシーンと、参照元で加えた変更（.ma のシーンのみ） |
| シーンの設定 | 長さの単位、フレームレート、上方向の軸（Y / Z） |

出力は `.usda`（テキスト）か `.usdz`（テクスチャも入った 1 つのファイル）です。

**.ma を使うことをおすすめします。** .mb は中身が公開されていない形式で、読めるものが限られます。今のところ、.mb ではアニメーションのキー、blinn・phong・standardSurface などのマテリアル、リファレンスは変換されません。

## できないこと

次のものは警告を出して飛ばすか、近いものに置き換えて、変換を続けます。

- **ヒストリーが残っていて、形がファイルに入っていないメッシュ**：形を計算し直せるのは Maya だけなので、出力されません（[Maya での準備](#maya-での準備)）
- **skinCluster 以外の変形**：ブレンドシェイプ・ラティスなどは反映されず、変形前の形になります
- **コンストレイント・IK・エクスプレッションによる動き**：キーの付いた動きだけを変換します
- **NURBS・カーブ・カメラ・ライト**
- **上の表に無いシェーダー**：灰色のマテリアルになります
- **file 以外のテクスチャ**（ramp・checker など）**と、高さのバンプマップ**
- **ロックされた法線**：ハード・ソフトエッジから計算した法線になります
- **UDIM のテクスチャ**：ファイル名をそのまま書くだけです

変換結果を Maya で開いて比べる確認はしていません。大事なデータは、読み込んだ先で見た目を確かめてください。

## インストール

Windows（64 ビット）で動きます。

1. [Releases](https://github.com/myzkkzy/maya-scene-converter/releases) から zip をダウンロードして展開する（最初のリリース v0.1.0 は準備中です）
2. `msc.exe` を好きなフォルダに置く
   - 署名をしていないので、初めて実行するときに Windows の警告（SmartScreen）が出ることがあります
3. そのフォルダを PowerShell で開き、動くことを確かめる

```powershell
.\msc.exe --version
```

どのフォルダからでも `msc` だけで呼び出したいときは、`msc.exe` を置いたフォルダを環境変数 `PATH` に追加します。以下の例は、追加した場合の書き方です。追加していなければ、`msc` を `.\msc.exe` に読み替えてください。

### ソースからビルドする

[Rust](https://rustup.rs/) と Git を入れてから、次を実行します。`target\release\msc.exe` ができます。

```powershell
git clone https://github.com/myzkkzy/maya-scene-converter.git
cd maya-scene-converter
cargo build --release
```

## Maya での準備

シーンを自分で保存し直せるなら、先に次のようにしておくと確実です。

- ヒストリーを削除する。スキンの付いたメッシュは、スキンが消えないように「デフォーマ以外のヒストリ」だけを削除する
- コンストレイントや IK で動かしているものは、ジョイントやトランスフォームのキーにベイクする
- Maya ASCII（.ma）で保存する

## 使い方

### 1 つのシーンを変換する

```powershell
msc scene.ma                    # scene.ma と同じ場所に scene.usda
msc scene.ma -o out\hero.usda   # 出力先とファイル名を決める
msc scene.ma -o out/            # out フォルダ（無ければ作る）に scene.usda
msc scene.ma --copy-textures    # テクスチャも textures フォルダにコピーする
msc scene.ma --format usdz      # テクスチャも入った scene.usdz を作る
```

出力先に同じ名前の USD があれば上書きします（`textures` フォルダにある別の画像は残し、番号を付けてコピーします）。空白のあるパスは `"` で囲みます。

ほかのフォルダや PC に渡すときは、`--copy-textures` か `--format usdz` を使ってください。どちらも付けないと、USD は元の場所のテクスチャを参照します。

usdz で使える画像は、USD の決まりでは PNG・JPEG・EXR・AVIF だけです。TGA や TIFF なども警告を出して入れますが、読み込むソフトによっては表示されません。その場合は `--copy-textures` を使うか、画像を PNG などに変えてください。

### フォルダの中をまとめて変換する

```powershell
msc scenes -o out               # scenes の中の .ma / .mb をすべて変換
msc scenes -o out --recursive   # サブフォルダの中も変換
```

1 つが失敗しても残りの変換を続け、最後に結果の一覧を表示します。同じフォルダに同じ名前の .ma と .mb があるときは、.mb の出力が `<名前>_mb.usda` になります。

### アニメーションの範囲を決める

```powershell
msc walk.ma --frame-range 1:24  # 1〜24 フレームだけ
msc walk.ma --no-anim           # アニメーションなし
```

`--frame-range` を付けなければ、シーンに保存された再生範囲を使います。

## オプション

| オプション | 意味 |
|---|---|
| `-o`, `--output <パス>` | 出力先のファイル（`.usda` か `.usdz`）かフォルダ。まだ無いフォルダは最後に `/` を付ける。省略すると入力と同じ場所 |
| `--format <形式>` | `usda`（既定）か `usdz` |
| `--recursive` | フォルダを変換するとき、サブフォルダの中も変換する |
| `--frame-range <開始:終了>` | アニメーションを書き出すフレームの範囲 |
| `--no-anim` | アニメーションを書き出さない |
| `--no-skin` | ジョイントとウェイトを書き出さない（メッシュは変形前の形） |
| `--copy-textures` | テクスチャを出力先の `textures` フォルダにコピーする（usdz では不要） |
| `-v`, `--verbose` | 詳しいログを出す（`-vv`、`-vvv` でさらに詳しく） |
| `-h`, `--help` | ヘルプを表示する |
| `-V`, `--version` | バージョンを表示する |

終了コードは、成功（警告ありも含む）が 0、変換の失敗が 1、オプションの誤りが 2 です。

## ほかのソフトで読み込む

読み込みを実際に確かめているのは Blender だけです。ほかのソフトの手順は、それぞれの公式ドキュメントに基づいています。

### Blender

Blender 5.3 で確認しています。

1. File > Import > Universal Scene Description を選ぶ
2. `.usda` か `.usdz` を選んで Import USD を押す（設定は既定のままでよい）

- 単位と上方向の軸は、Blender に合わせて自動で変換されます
- ジョイントは Armature になります
- ジョイント以外の動きは、USD ファイルを読み続ける Transform Cache コンストレイントになります。読み込んだあとも USD ファイルを消したり動かしたりしないでください
- 参考：[Blender のマニュアル](https://docs.blender.org/manual/en/5.1/files/import_export/usd.html)

### Houdini

- **メッシュ（SOP）**：USD File Import ノードの File に指定する。編集するときは、ノードの設定で通常のジオメトリに展開（unpack）する
- **スキンの付いたキャラクター（SOP）**：UsdSkel Character Import ノードの Source を File にして、USD File に指定する
- **Solaris（LOP）**：Sublayer ノードの File に指定する
- 参考：[USD File Import](https://www.sidefx.com/docs/houdini/nodes/sop/usdimport.html)、[UsdSkel Character Import](https://www.sidefx.com/docs/houdini/nodes/sop/kinefx--usdcharacterimport.html)、[Sublayer](https://www.sidefx.com/docs/houdini/nodes/lop/sublayer.html)

### Unity

プレリリース版の USD Importer パッケージ（`com.unity.importer.usd`）を使います。テクスチャも一緒に入る `--format usdz` が簡単です。

1. Package Manager で `com.unity.importer.usd` を追加する
2. `.usdz` をプロジェクトの Assets フォルダに入れる

- `.usda` を使うときは、`--copy-textures` を付けて変換し、`textures` フォルダも一緒に Assets に入れます。そのあと Inspector で Import を有効にします
- 参考：[USD Importer のマニュアル](https://docs.unity3d.com/Packages/com.unity.importer.usd@1.0/manual/index.html)

### Unreal Engine

1. Edit > Plugins で USD Importer を有効にして、エディターを再起動する
2. Window > Virtual Production > USD Stage を開く
3. USD Stage の File > Open でファイルを開く
4. アセットとして取り込むときは、File > Import Into Level を選ぶ

- 参考：[USD Stage Editor のクイックスタート](https://dev.epicgames.com/documentation/en-us/unreal-engine/usd-stage-editor-quick-start-in-unreal-engine)

## うまくいかないとき

変換できなかったものは `WARN` で始まる行に出ます。

| 警告の一部 | 原因と対処 |
|---|---|
| `construction history (...), which is not evaluated` | ヒストリーが残っていて形が入っていない。Maya でヒストリーを削除して保存し直す |
| `no vertices or faces in the file` | メッシュの形がファイルに入っていない。Maya でヒストリーを削除して保存し直す |
| `texture ... not found` | 画像が見つからない。シーンと同じフォルダ（または `sourceimages`）に置いて、もう一度変換する |
| `reference ... not found` | 参照先のシーンが見つからない。参照元のシーンと同じフォルダに置いて、もう一度変換する |
| `shader type ... is not supported; using grey` | 対応していないシェーダー。Maya で standardSurface などに替えるか、読み込んだ先で設定する |
| `skipped unsupported command` | 変換に使わないコマンドを読み飛ばした。見た目に問題がなければ気にしなくてよい |

解決しないときは、`-v` を付けたときの表示を添えて [Issues](https://github.com/myzkkzy/maya-scene-converter/issues) に知らせてください。表示にはファイルのパスやノードの名前が含まれるので、公開してよいか確かめてから貼ってください。

## 開発者向け

設計・テスト・開発の進め方は [docs/README.md](docs/README.md)、これからの予定は [docs/roadmap.md](docs/roadmap.md) にあります。

## ライセンス

[MIT](LICENSE) です。配布する zip には、組み込んでいるライブラリのライセンスも入っています。

Maya は Autodesk, Inc. の商標です。このツールは Autodesk とは関係がありません。
