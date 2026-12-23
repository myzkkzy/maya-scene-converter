# 0031. リリースの zip の名前は OS と CPU で付ける

- 状態：採用
- 日付：2026-12-23

## 状況
リリースの zip は `msc-<版>-<ターゲット>.zip` で、Rust のターゲット名をそのまま使っている（[ADR 0010](0010-tool-name-msc.md)、[0026](0026-release-by-tag.md)）。Linux 版の `x86_64-unknown-linux-musl` の `unknown` は「特定のメーカー向けではない」という意味だが、Rust を知らない人には不具合のように見える。macOS 版の `aarch64-apple-darwin` も、macOS 用だと分かりにくい。

## 決定
v0.2.0 の次のリリースから、zip の名前を `msc-<版>-<OS>-<CPU>.zip` にする。

| ターゲット | zip |
|---|---|
| `x86_64-pc-windows-msvc` | `msc-<版>-windows-x64.zip` |
| `x86_64-unknown-linux-musl` | `msc-<版>-linux-x64.zip` |
| `aarch64-apple-darwin` | `msc-<版>-macos-arm64.zip` |

- 展開してできるフォルダも同じ名前にする
- ビルドするターゲットと zip の中身は変えない。公開済みの zip の名前も変えない
- ADR 0010・0026・0030 のうち、zip の名前の部分を置き換える

## 理由
- 利用者は Maya を使う人で、Rust を知っているとは限らない。OS の名前がそのまま入っていれば選べる
- `x64` と `arm64` は、ほかのツールの配布でもよく使われる書き方

検討したほかの案：
- ターゲット名のままにして README で説明する：zip の一覧だけを見た人には伝わらない
- CPU を書かない：Intel の Mac で macOS 版をダウンロードしてしまう。あとで CPU を増やすときに名前を変えることになる

## 影響
- 名前を決め打ちしてダウンロードしている人は、次のリリースで直す必要がある
- ターゲット名を前提にするツール（cargo-binstall など）は、そのままでは zip を見つけられない
