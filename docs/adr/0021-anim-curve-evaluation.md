# 0021. animCurve の評価は AnimX の計算式に従い、公開されていない接線は推測で求める

- 状態：提案
- 日付：2026-12-18

## 状況
#18 で、animCurve（`animCurveTL` / `TA` / `TU` / `TT`）を任意のフレームで評価する（[ADR 0005](0005-bake-animation-per-frame.md)）。Maya は使えない（[ADR 0001](0001-rust-single-binary.md)）ので、計算式の出典が必要になる。

- Autodesk は、Maya と同じ方法でカーブを評価するライブラリ AnimX（[github.com/Autodesk/animx](https://github.com/Autodesk/animx)、Apache-2.0）を公開している。キーの間の評価、pre / post infinity、`auto`・`autoMix`・`autoEase` の接線の計算式がある
- ただし、.ma に値が保存されない接線のうち spline・clamped・plateau・linear・flat の計算式は、AnimX にも Autodesk のドキュメントにも無い
- .ma の `kix` `kiy` `kox` `koy` の単位も、ノードのリファレンスに書かれていない

## 決定
- **キーの間**：AnimX の式を Rust で書き直す（コードは写さない）
  - weighted でないカーブ：2 つのキーの値と接線の傾きを使う 3 次の Hermite 曲線
  - weighted のカーブ：接線の 1/3 の位置にハンドルを置いた 3 次 Bezier 曲線。時刻からパラメーターを数値的に解く。時刻が戻らないよう、ハンドルの x を区間の中に収める
  - out 接線が step なら前のキーの値、stepnext なら次のキーの値
- **pre / post infinity**：AnimX の式（constant・linear・cycle・cycle with offset・oscillate）
- **接線**
  - fixed：保存された値を使う
  - auto・autoMix・autoEase：AnimX の式。最初と最後のキーは flat
  - 次は推測で求める
    - spline：前後のキーを結ぶ傾き。端のキーは隣のキーへの傾き
    - linear：隣のキーへの傾き
    - flat：傾き 0
    - clamped：前か後のキーと値が同じなら 0、それ以外は spline
    - plateau：auto と同じ（山と谷は平ら、行き過ぎない）
  - slow・fast・不明な種類は spline として扱う
- **単位**：キーの時刻と値は `setAttr` に書かれたまま（シーンの時間単位のフレーム、シーンの単位）。保存された接線は、x を秒、y を Maya の内部単位（センチメートル・ラジアン）とみなし、フレームとシーンの単位に直す（推測）

## 理由
- AnimX は Autodesk が公開したもので、Maya と同じ評価をうたっている
- コードを移植せず式だけを使えば、Apache-2.0 の表示を足さなくてよい
- 推測した接線も、キーの値を必ず通り、隣のキーを結ぶ形になるので、大きくは崩れない

## 影響
- 推測した接線（spline・clamped・plateau・linear・flat）と接線の単位は、Maya と一致する保証が無い。テストの期待値は自分の式から求めたもの（docs/testing.md）
- Maya で作ったシーンと見比べて違いが見つかったら、この ADR を改める
- 回転の補間（クォータニオン）、`animCurveU*`（driven key）は対象外
