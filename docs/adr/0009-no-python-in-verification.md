# 0009. 検証にも Python を使わない

- 状態：採用
- 日付：2026-12-17

## 状況
USD の公式の検証ツール（usdchecker・usdview）は OpenUSD の Python パッケージ（usd-core）で動く。開発環境にも追加の依存を入れたくない。

## 決定
検証に Python・usd-core を使わない。次の方法で確かめる。
- `cargo test`：変換結果の値と、書き出した .usda の構文を Rust のテストで確かめる
- Blender で USD を読み込んで目で確かめる（Blender は自分の Python を同梱しているので、別に入れる必要はない）

## 理由
- 開発環境を Rust のツールチェーンだけにそろえ、CI も単純にする

## 影響
- usdchecker のような USD の仕様の網羅的なチェックは無い。テストで必須の属性と構文を確かめて補う
- Blender で読めても、ほかの DCC で読めないことがありうる。見つけたらテストを足す
