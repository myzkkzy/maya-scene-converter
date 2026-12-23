# ADR（Architecture Decision Records）

技術的な決めごとを、理由とともに残す。

## 書き方
- ファイル名：`NNNN-<英語の短い名前>.md`（4 桁の連番）
- 決めたことを変えるときは、既存の ADR を書き換えず、新しい ADR を追加して古いほうの「状態」を「置き換え（ADR NNNN）」にする
- ADR の追加・変更はユーザーに確認してから行う

### テンプレート
```markdown
# NNNN. <タイトル>

- 状態：提案 / 採用 / 置き換え（ADR NNNN） / 廃止
- 日付：YYYY-MM-DD

## 状況
何が問題で、どんな条件があるか。

## 決定
何をすることにしたか。

## 理由
なぜそうしたか。検討したほかの案と、選ばなかった理由。

## 影響
この決定で良くなること、悪くなること、守らないといけないこと。
```

## 一覧
| ADR | タイトル | 状態 |
|---|---|---|
| [0001](0001-rust-single-binary.md) | Rust で単一の実行ファイルにする | 採用 |
| [0002](0002-write-usda-without-openusd.md) | OpenUSD を使わず .usda を自前で書き出す | 採用 |
| [0003](0003-parse-ma-mb-without-maya.md) | Maya を使わず .ma / .mb を直接読む | 採用 |
| [0004](0004-shared-node-graph-for-ma-and-mb.md) | .ma と .mb を同じ Node グラフに読み込む | 採用 |
| [0005](0005-bake-animation-per-frame.md) | アニメーションはフレームごとに焼き込む | 採用 |
| [0006](0006-construction-history-not-evaluated.md) | コンストラクションヒストリーは評価しない | 採用 |
| [0007](0007-windows-first.md) | 最初は Windows だけを対象にする | 採用 |
| [0008](0008-sample-scenes-outside-repo.md) | 動作確認用のシーンとローカルのパスは git 管理の外に置く | 採用 |
| [0009](0009-no-python-in-verification.md) | 検証にも Python を使わない | 採用 |
| [0010](0010-tool-name-msc.md) | ツール名を msc にする | 採用（zip の名前は ADR 0031 で置き換え） |
| [0011](0011-github-flow-and-conventional-commits.md) | GitHub flow と Conventional Commits を採用する | 採用（マージの担当は ADR 0016 で置き換え） |
| [0012](0012-verify-mb-with-public-samples.md) | .mb は公開サンプルで確かめる | 採用 |
| [0013](0013-pin-rust-toolchain.md) | Rust のツールチェーンを固定する | 採用 |
| [0014](0014-utf8-internally.md) | 内部は UTF-8 で扱い、入力の文字コードを変換する | 採用 |
| [0015](0015-ascii-prim-names.md) | USD の prim 名は ASCII の識別子にする | 採用 |
| [0016](0016-claude-merges-with-permission.md) | ユーザーが許可した PR は Claude がマージする | 採用 |
| [0017](0017-units-and-up-axis.md) | 単位はメタデータで伝え、upAxis は top カメラの位置から決める | 採用 |
| [0018](0018-material-prims-in-looks-scope.md) | マテリアルは Looks スコープに置き、シェーダーの名前を付ける | 採用 |
| [0019](0019-texture-paths.md) | テクスチャは出力先からの相対パスで参照し、コピーは出力先の textures/ に置く | 採用（ファイルの探し方は ADR 0028 で置き換え） |
| [0020](0020-skeleton-per-root-joint.md) | ルート joint ごとに Skeleton を作り、スキンするメッシュとの共通の親を SkelRoot にする | 採用 |
| [0021](0021-anim-curve-evaluation.md) | animCurve の評価は AnimX の計算式に従い、公開されていない接線は推測で求める | 採用 |
| [0022](0022-read-mb-as-ma-commands.md) | .mb は .ma と同じコマンドに直して読み、ノード型と値の書き方は公開サンプルから推測する | 採用 |
| [0023](0023-usdz-package.md) | usdz は自前の zip で書き、テクスチャを textures/ に入れる | 採用 |
| [0024](0024-expand-references.md) | リファレンスは同じ Node グラフに展開し、編集の書式は公開シーンから読み取る | 採用 |
| [0025](0025-mit-license.md) | ライセンスを MIT にする | 採用 |
| [0026](0026-release-by-tag.md) | リリースは Cargo.toml と同じ版のタグで行い、リリースノートはコミットから作る | 採用（zip の名前は ADR 0031、リリースノートの作り方は ADR 0032 で置き換え） |
| [0027](0027-damaged-scenes.md) | 壊れたシーンでも必ず終わり、正しい USD だけを書く | 採用 |
| [0028](0028-find-files-of-other-computers.md) | 別の PC のパスは、後ろの部分が長く一致するファイルを探す | 採用 |
| [0029](0029-macos-universal-unsigned.md) | macOS は 1 つの実行ファイルにまとめ、Apple の署名と公証はしない | 置き換え（ADR 0030） |
| [0030](0030-macos-apple-silicon-only.md) | macOS は Apple Silicon だけに対応し、Apple の署名と公証はしない | 採用（zip の名前は ADR 0031 で置き換え） |
| [0031](0031-zip-names.md) | リリースの zip の名前は OS と CPU で付ける | 採用 |
| [0032](0032-bilingual-release-notes.md) | リリースノートは英語と日本語で書き、版ごとのファイルに置く | 採用 |
