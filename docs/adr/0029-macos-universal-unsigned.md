# 0029. macOS は 1 つの実行ファイルにまとめ、Apple の署名と公証はしない

- 状態：置き換え（[ADR 0030](0030-macos-apple-silicon-only.md)）
- 日付：2026-12-22

## 状況
#30 で macOS に対応する。Apple Silicon と Intel の 2 種類の CPU があり、別々に配るか、両方で動く 1 つのファイル（universal binary）にまとめるかを決める。署名と公証も、要るかを決める。

- Apple Silicon では、署名の無いプログラムは動かない。ただし、誰の署名かを示さない ad-hoc 署名でよく、Rust のリンカーが自動で付ける
- ブラウザでダウンロードしたプログラムは、Apple の Developer ID で署名して公証を受けていないと、最初の実行が止められる。利用者が「システム設定」の「プライバシーとセキュリティ」で「このまま開く」を選べば実行できる（[Apple の説明](https://support.apple.com/en-us/102445)）
- Developer ID と公証には、Apple Developer Program（年 99 ドル）への登録が要る

## 決定
- `aarch64-apple-darwin` と `x86_64-apple-darwin` をビルドし、`lipo` で 1 つの `msc` にまとめる。zip は `msc-<版>-universal-apple-darwin.zip`
- まとめたあとに ad-hoc 署名を付け直す。Developer ID の署名と公証はしない。初めて実行するときの手順を README に書く
- CI は `macos-latest`（Apple Silicon）で両方をテストする。Intel 用は Rosetta 2 で動かす

## 理由
- 1 つにまとめれば、利用者は自分の Mac の CPU を調べずに済む。ファイルは約 2 倍になるが、数 MB で収まる
- Windows でも署名をしていない（[ADR 0026](0026-release-by-tag.md)）。初めの 1 回の手間のために、毎年の費用と、証明書を GitHub に預ける管理を増やすほどではない

検討したほかの案：
- CPU ごとに zip を分ける：ファイルは小さいが、選び間違えると動かない
- Developer ID で署名して公証を受ける：警告は出なくなる。利用者が増えて必要になったら、あらためて決める
- Homebrew で配る：配布用のリポジトリの管理が増える
- Intel 用を Intel のランナーで試す：GitHub の Intel のランナーは 2027 年に無くなる予定

## 影響
- macOS では、最初の実行の前に利用者の操作が 1 回要る。会社などで管理されている Mac では、許可できないことがある
- C ライブラリは macOS のもの（`/usr/lib/libSystem.B.dylib`）を使う。macOS は完全な静的リンクに対応していないが、どの Mac にもあるので、追加で入れるものは無い
- 動く macOS の版は Rust の決まりに従う（Apple Silicon は 11 以降、Intel は 10.12 以降）。確かめるのは CI の版だけ
- Rosetta 2 と Intel のランナーが使えなくなったら、Intel 用をテストできなくなる。そのときに Intel 対応を続けるかを決める
