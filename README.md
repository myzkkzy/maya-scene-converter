# maya-scene-converter

Maya のシーン（.ma / .mb）を、Maya なしで USD に変換するコマンドラインツール `msc` です。依存するライブラリやランタイムのない、単一の実行ファイルとして配布します（開発中）。

- ドキュメント：[docs/README.md](docs/README.md)
- ロードマップ：[docs/roadmap.md](docs/roadmap.md)

## 使い方

```powershell
msc scene.ma                  # scene.usda を scene.ma と同じ場所に書き出す
msc scene.ma -o out/          # out/scene.usda に書き出す（フォルダが無ければ作る）
msc scene.ma -o out/a.usda    # out/a.usda に書き出す
msc scene.ma -v               # 詳しいログを出す
```

- 今のところ、.ma のメッシュ・階層・単位・upAxis を変換します。マテリアル・スキン・アニメーション・.mb・フォルダの一括変換は開発中です（[ロードマップ](docs/roadmap.md)）
- 変換できなかったもの（ヒストリーの残るメッシュなど）は警告して飛ばし、変換は続けます。終了コードは、成功（警告ありも含む）が 0、失敗が 1 です
