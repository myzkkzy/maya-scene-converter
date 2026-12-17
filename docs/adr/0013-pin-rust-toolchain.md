# 0013. Rust のツールチェーンを固定する

- 状態：採用
- 日付：2026-12-17

## 状況
CI は最新の stable（1.100.1）、ローカルは 1.96.1 を使っていて、版が違っていた。clippy の警告や rustfmt の書式は版によって変わるため、ローカルで通っても CI で落ちることがある（[#35](https://github.com/myzkkzy/maya-scene-converter/issues/35)）。

## 決定
- リポジトリ直下の `rust-toolchain.toml` で Rust の版（と rustfmt・clippy、Windows のターゲット）を固定する。今は 1.100.1
- ローカルも CI も、このファイルの版を使う。CI は版が一致しなければ失敗させる
- 版を上げるときは、issue と PR で上げる（手順は [development-workflow.md](../development-workflow.md)）

## 理由
- 同じ版なら、ローカルのチェックが通れば CI も通る
- rustup は `rust-toolchain.toml` を読んで自動で版を切り替えるので、開発者の手間がない
- `stable` と書くだけでは、いつ版が変わるかが人と CI で揃わない

## 影響
- 新しい stable が出ても自動では上がらない。おおむね 6 週間ごとに、手動で上げる
- 版を上げた PR で出た新しい clippy の警告は、その PR で直す
- `Cargo.toml` の `rust-version`（1.85）は「ビルドできる最低の版」で、固定した版とは別。edition 2024 が使える最低の版なので、そのままにする
