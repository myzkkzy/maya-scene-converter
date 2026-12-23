# 0030. macOS は Apple Silicon だけに対応し、Apple の署名と公証はしない

- 状態：採用（zip の名前は [ADR 0031](0031-zip-names.md) で置き換え）
- 日付：2026-12-23

## 状況
[ADR 0029](0029-macos-universal-unsigned.md) では、Apple Silicon と Intel の両方で動く 1 つの実行ファイルを配ることにした。v0.2.0 で公開する前に、Intel に対応し続けるかを見直す。

- Intel の実機が無く、Apple Silicon の Mac で Rosetta 2 を使って確かめるしかない。Rosetta 2 と GitHub の Intel のランナーは、いずれ使えなくなる
- GitHub の macOS のマシンは混んでいて、割り当てられずに 15 分で打ち切られるジョブがある。いまは PR ごとに最大 3 台を借りる
- 一度公開すると、やめたときに使っている人が困る

## 決定
ADR 0029 を置き換える。
- macOS は `aarch64-apple-darwin`（Apple Silicon、M1 以降）だけをビルドし、テストして配る。zip は `msc-<版>-aarch64-apple-darwin.zip`
- Intel の Mac 用の実行ファイルは配らず、CI でも確かめない
- Apple の Developer ID の署名と公証は、ADR 0029 と同じくしない。Rust のリンカーが付ける ad-hoc 署名をそのまま使い、初めて実行するときの手順を README に書く

## 理由
- 実機で確かめたものだけを配れる
- CI とリリースで借りる macOS のマシンが減り、待ちが短くなる。`lipo` でまとめて署名し直す手順も要らない
- zip が小さくなる

検討したほかの案：
- 両方に対応する（ADR 0029）：Intel の Mac でもそのまま使えるが、確かめられないものを配り続けることになる
- Intel 用もビルドだけして、テストせずに配る：動かなくても気づけない

## 影響
- Intel の Mac では、配布した `msc` は動かない。ソースからビルドすることはできるが、動作は確かめない
- 動く macOS は 11 以降（Rust の決まり）。確かめるのは CI の版だけ
- macOS では、最初の実行の前に利用者の操作が 1 回要る。会社などで管理されている Mac では、許可できないことがある
- C ライブラリは macOS のもの（`/usr/lib/libSystem.B.dylib`）を使う。どの Mac にもあるので、追加で入れるものは無い
