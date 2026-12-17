# ドキュメント

`msc`（maya-scene-converter）は、Maya のシーン（.ma / .mb）を Maya なしで USD に変換するコマンドラインツールです。依存するライブラリやランタイムのない、単一の実行ファイルとして配布します。

| ドキュメント | 内容 |
|---|---|
| [tech-stack.md](tech-stack.md) | 技術スタック：言語・crate・ビルド設定、使わないもの |
| [architecture.md](architecture.md) | アーキテクチャ：モジュール構成・データの流れ・Maya と USD の対応表・CLI の仕様・制約 |
| [roadmap.md](roadmap.md) | マイルストーンと issue の一覧 |
| [development-workflow.md](development-workflow.md) | 開発ワークフロー：GitHub flow・Conventional Commits・CI・リリース・Claude の作業手順 |
| [testing.md](testing.md) | テスト：手書き fixture・実データ・Blender での確認 |
| [adr/](adr/README.md) | ADR（技術的な決めごとの記録） |

動作確認用のシーンはリポジトリ直下の `samples/`（git 管理外）に置きます。ローカルの設定（cargo・Blender のパスなど）は、リポジトリ直下の `CLAUDE.local.md` に書きます（テンプレートは [CLAUDE.local.example.md](../CLAUDE.local.example.md)）。
