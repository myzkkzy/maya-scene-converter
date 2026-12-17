# 0007. 最初は Windows だけを対象にする

- 状態：採用
- 日付：2026-12-17

## 状況
利用者と開発者の主な環境は Windows。最初から 3 つの OS に対応すると、CI とテストの手間が増える。

## 決定
v0.1.0（M6）までは Windows（`x86_64-pc-windows-msvc`）だけを対象にする。Linux（musl 静的リンク）と macOS（Apple Silicon・Intel）は M7 で対応する。

## 理由
- 先に変換の機能をそろえることを優先する
- Rust は OS をまたいで同じコードが動くので、後から足しやすい

## 影響
- M6 までの CI は windows-latest だけで動かす
- それでも、OS に依存するコード（パスの区切り・大文字と小文字など）は `std::path` を使って書き、後で困らないようにする
- パスの扱いの違いは [#31](https://github.com/myzkkzy/maya-scene-converter/issues/31) で対応する
