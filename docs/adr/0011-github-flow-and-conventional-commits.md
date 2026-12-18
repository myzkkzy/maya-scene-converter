# 0011. GitHub flow と Conventional Commits を採用する

- 状態：採用（マージの担当は ADR 0016 で置き換え）
- 日付：2026-12-17

## 状況
ブランチの運用とコミットメッセージの書き方を決める。開発は少人数（ユーザーと Claude）で、リリースは main から行う。

## 決定
- **GitHub flow**：main は常にビルド・テストが通る状態にする。作業ごとに main から短命のブランチ `<type>/<issue番号>-<短い名前>` を切り、PR でスカッシュマージする。マージ後にブランチを消す。リリースは main のコミットにタグ `vX.Y.Z` を付けて行う。develop・release ブランチは作らない
- **Conventional Commits 1.0.0**：`<type>(<scope>)!: <要約>`。要約は日本語。PR のタイトルも同じ形にする
- **SemVer**：feat → minor、fix → patch、破壊的変更 → major（1.0.0 までは minor）
- マージ・タグ付け・リポジトリ設定の変更はユーザーが行う。Claude は行わない

## 理由
- GitHub flow は手順が少なく、少人数で 1 本の main から配布する開発に合う
- Conventional Commits にすると、履歴から変更の種類が読め、リリースノートとバージョン番号を決めやすい
- スカッシュマージにすると、main の履歴が 1 PR＝1 コミットの Conventional Commits になる

## 影響
- 詳しい運用は [development-workflow.md](../development-workflow.md) に書く
- リポジトリの設定（スカッシュマージだけを許可・main の保護）は [#2](https://github.com/myzkkzy/maya-scene-converter/issues/2) で行う
