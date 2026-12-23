# 0010. ツール名を msc にする

- 状態：採用（zip の名前は [ADR 0031](0031-zip-names.md) で置き換え）
- 日付：2026-12-17

## 状況
実行ファイルの名前を決める。`maya2usd` は Autodesk の公式プラグイン maya-usd と紛らわしい。

## 決定
実行ファイル名・Cargo のパッケージ名を **`msc`**（maya-scene-converter の略）にする。

## 理由
- リポジトリ名とそろい、短くてコマンドラインで打ちやすい
- Autodesk の製品名と紛らわしくない

## 影響
- Windows では `msc.exe`。リリースの zip 名は `msc-<バージョン>-<ターゲット>.zip` にする
