# CLAUDE.local.md（テンプレート）

このファイルをコピーして `CLAUDE.local.md` を作り、`<ここに記入>` を自分の環境の値に書き換えてください。
`CLAUDE.local.md` は `.gitignore` で除外されており、コミットされません。

Claude は作業の最初にこのファイルを読みます。値が空のままの項目が必要になったときは、Claude はパスを推測せずに記入を頼みます。

## ツール
- cargo：`<ここに記入>`（例：`.../.cargo/bin/cargo.exe`。PATH に通っていれば `cargo`）
- rustc：`<ここに記入>`
- Blender（目視確認用・任意）：`<ここに記入>`

## データ
動作確認用のシーンは、リポジトリ直下の `samples/` に置きます。`samples/` は `.gitignore` で除外されており、コミットされません（[docs/testing.md](docs/testing.md)）。パスはリポジトリ直下からの相対パスです。

- 自分で用意した .ma（`MSC_SAMPLES_DIR` として渡す）：`samples/ma`
- 公開サンプル（.mb など。docs/testing.md の一覧からダウンロードしたもの）：`samples/public`
- 変換結果の出力先：`out`

既定の場所と違うところに置くときは、上の値を書き換えてください。

## メモ（任意）
- 用意した .ma の内容（メッシュ・マテリアル・スキン・アニメーションの有無、保存した Maya のバージョンなど）：`<ここに記入>`
