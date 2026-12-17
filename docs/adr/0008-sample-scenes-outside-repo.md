# 0008. 動作確認用のシーンとローカルのパスは git 管理の外に置く

- 状態：採用
- 日付：2026-12-17

## 状況
動作確認に使う実際の .ma は、書籍用のデータなどで公開できない。リポジトリは public。開発者ごとに、ツールの場所が違う。

## 決定
- 動作確認用のシーンは、リポジトリ直下の **`samples/`** に置く。`samples/` は `.gitignore` で除外し、コミットしない
  - `samples/ma/`：ユーザーが用意した .ma
  - `samples/public/`：ダウンロードした公開サンプル（[ADR 0012](0012-verify-mb-with-public-samples.md)）
- リポジトリにコミットするのは、テスト用に手書きした最小の .ma（`tests/fixtures/`）だけ
- ローカルの設定（cargo・rustc・Blender のパス、samples の置き場所、出力先）は、リポジトリ直下の `CLAUDE.local.md` に書く。このファイルも `.gitignore` で除外する
- テンプレートとして `CLAUDE.local.example.md` を管理する。新しい項目が要るときはテンプレートに足す
- 実データのテストは、環境変数 `MSC_SAMPLES_DIR` でフォルダを渡したときだけ動く（`#[ignore]` のテスト）

## 理由
- 公開できないデータとローカルのパスを、誤ってコミット・公開しないため
- リポジトリの中に置くことで、samples の場所がどの PC でも同じ相対パスになり、Claude が迷わない
- Claude が毎回チャットでパスを聞かなくても、`CLAUDE.local.md` を読めば作業できるようにするため

## 影響
- CI では実データのテストは動かない。PR の前にローカルで実行する
- `CLAUDE.local.md` が無い、または必要な項目が空のときは、Claude はパスを推測せずユーザーに記入を頼む
- ローカルのパスや `samples/ma/` の中身（ファイル名・キャラクター名など）は、docs・コード・コミット・issue・PR に書かない
- `.gitignore` から `/samples` を外さない。`git add -f` で samples のファイルを追加しない
