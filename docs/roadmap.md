# ロードマップ

マイルストーンと issue は GitHub で管理する：[Milestones](https://github.com/myzkkzy/maya-scene-converter/milestones)

最初は Windows だけを対象に v0.1.0（M6）まで進め、Linux・macOS は M7 で対応する（[ADR 0007](adr/0007-windows-first.md)）。
各マイルストーンは前のマイルストーンの上に積み上がる。M5（.mb）は M1〜M4 の変換をそのまま使うので、.ma で一通り動いてから取りかかる。

```
M0 開発基盤 → M1 静的メッシュ → M2 マテリアル → M3 スキン → M4 アニメ → M5 .mb → M6 v0.1.0（Windows） → M7 Linux・macOS
```

## M0 開発基盤
ドキュメント・リポジトリ設定・Cargo プロジェクト・CI（Windows）・テストの足場。
- [#1](https://github.com/myzkkzy/maya-scene-converter/issues/1) 開発ドキュメントと ADR を整備する
- [#2](https://github.com/myzkkzy/maya-scene-converter/issues/2) リポジトリ設定（スカッシュマージ・main の保護）
- [#3](https://github.com/myzkkzy/maya-scene-converter/issues/3) Cargo プロジェクトと CLI の骨組みを作る
- [#4](https://github.com/myzkkzy/maya-scene-converter/issues/4) GitHub Actions で Windows の CI を作る
- [#5](https://github.com/myzkkzy/maya-scene-converter/issues/5) テスト用 fixture と samples（MSC_SAMPLES_DIR）の足場を作る

## M1 .ma → USD 静的メッシュ
.ma を読み、メッシュ（頂点・面・UV・法線）と階層を .usda に書き出す。
- [#6](https://github.com/myzkkzy/maya-scene-converter/issues/6) .usda ライターを作る
- [#7](https://github.com/myzkkzy/maya-scene-converter/issues/7) .ma のレキサー・パーサーを作る
- [#8](https://github.com/myzkkzy/maya-scene-converter/issues/8) 中間表現（Node グラフ）を作る
- [#9](https://github.com/myzkkzy/maya-scene-converter/issues/9) DAG 階層とワールド行列を計算する
- [#10](https://github.com/myzkkzy/maya-scene-converter/issues/10) メッシュ（頂点・面・UV・法線）を USD に書き出す
- [#11](https://github.com/myzkkzy/maya-scene-converter/issues/11) 単位と upAxis を変換する
- [#12](https://github.com/myzkkzy/maya-scene-converter/issues/12) CLI で 1 ファイルを変換する

## M2 マテリアル・テクスチャ
- [#13](https://github.com/myzkkzy/maya-scene-converter/issues/13) shadingEngine とフェース単位の割り当てを読む
- [#14](https://github.com/myzkkzy/maya-scene-converter/issues/14) シェーダーを UsdPreviewSurface に変換する
- [#15](https://github.com/myzkkzy/maya-scene-converter/issues/15) file ノードを UsdUVTexture に変換する

## M3 スケルトン・スキン
- [#16](https://github.com/myzkkzy/maya-scene-converter/issues/16) joint 階層を UsdSkel の Skeleton に変換する
- [#17](https://github.com/myzkkzy/maya-scene-converter/issues/17) skinCluster を jointIndices・jointWeights に変換する

## M4 アニメーション
- [#18](https://github.com/myzkkzy/maya-scene-converter/issues/18) animCurve を評価する
- [#19](https://github.com/myzkkzy/maya-scene-converter/issues/19) アニメーションをフレームごとに焼き込んで出力する
- [#20](https://github.com/myzkkzy/maya-scene-converter/issues/20) フレーム範囲を指定する

## M5 .mb 対応
.mb の実データは無いため、公開サンプルで確かめる（[ADR 0012](adr/0012-verify-mb-with-public-samples.md)）。使えるサンプルが見つからなければ、M5 を M6 の後ろに回すかをユーザーと決める。
- [#21](https://github.com/myzkkzy/maya-scene-converter/issues/21) .mb の IFF チャンクを読む
- [#22](https://github.com/myzkkzy/maya-scene-converter/issues/22) .mb を Node グラフに流し込む
- [#23](https://github.com/myzkkzy/maya-scene-converter/issues/23) .mb で読めない属性を警告する

## M6 Windows 初回リリース v0.1.0
- [#24](https://github.com/myzkkzy/maya-scene-converter/issues/24) usdz で出力する
- [#25](https://github.com/myzkkzy/maya-scene-converter/issues/25) フォルダを一括で変換する
- [#26](https://github.com/myzkkzy/maya-scene-converter/issues/26) リファレンス（file -r）を展開する
- [#27](https://github.com/myzkkzy/maya-scene-converter/issues/27) README と使い方を書く
- [#28](https://github.com/myzkkzy/maya-scene-converter/issues/28) リリースのワークフローを作る
- [#65](https://github.com/myzkkzy/maya-scene-converter/issues/65) 敵対的なテストで不具合を洗い出して直す
- [#67](https://github.com/myzkkzy/maya-scene-converter/issues/67) v0.1.0 をリリースする

## M7 Linux・macOS 対応
- [#29](https://github.com/myzkkzy/maya-scene-converter/issues/29) Linux（musl 静的リンク）のビルドと CI を追加する
- [#30](https://github.com/myzkkzy/maya-scene-converter/issues/30) macOS（Apple Silicon・Intel）のビルドと CI を追加する
- [#31](https://github.com/myzkkzy/maya-scene-converter/issues/31) OS によるパスの扱いの違いをなくす
- [#74](https://github.com/myzkkzy/maya-scene-converter/issues/74) v0.2.0 をリリースする
- [#76](https://github.com/myzkkzy/maya-scene-converter/issues/76) macOS の対応を Apple Silicon だけにする

## issue の追加
新しい作業は issue を作り、マイルストーンとラベル（`area: *`・`platform: *`・`enhancement` / `bug` / `documentation`）を付けてから始める。このファイルの一覧も更新する。
