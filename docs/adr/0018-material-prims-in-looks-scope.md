# 0018. マテリアルは Looks スコープに置き、シェーダーの名前を付ける

- 状態：採用
- 日付：2026-12-18

## 状況
#13 で、Maya の shadingEngine（オブジェクト全体・面ごとの割り当て）を USD の `material:binding` と `GeomSubset` にする。そのために、`Material` prim を USD のどこに置くか、どんな名前にするかを決める必要がある。

- USD のファイルを別のファイルから参照（reference）すると、`defaultPrim` の下だけが取り込まれる。`defaultPrim` の外に置いたマテリアルは参照先から見えず、割り当てが切れる
- この変換では、メッシュを持つルートの transform が 1 つのときだけ `defaultPrim` を設定している（#10）
- Maya の shadingEngine の名前（`lambert2SG` など）より、サーフェスシェーダーの名前（`lambert2`）のほうが、ユーザーが付けたマテリアルの名前であることが多い

## 決定
- マテリアルは `Scope "Looks"` の下に `Material` として置く
  - ルートの prim が 1 つのとき：そのルートの下（`/<root>/Looks`）。参照しても割り当てが切れない
  - ルートの prim が複数のとき：いちばん上（`/Looks`）
  - `Looks` の名前は先に確保し、同じ名前の transform があれば、そちらに `_1` を付ける
- `Material` の名前は、shadingEngine の `surfaceShader` につながるシェーダーの名前にする。シェーダーが無いときは shadingEngine の名前。`initialShadingGroup` は、Maya が既定の接続を保存しないため `lambert1` にする
- オブジェクト全体の割り当ては Mesh の `material:binding`、面ごとの割り当ては `GeomSubset`（`elementType = "face"`、`familyName = "materialBind"`）の `material:binding` にする。Mesh には `subsetFamily:materialBind:familyType = "nonOverlapping"` を付ける。すべての面が 1 つのグループに入るときは、オブジェクト全体の割り当てとして書く
- インスタンス（複数の親を持つ shape）は、`instObjGroups[i]` を i 番目の親の割り当てとして、親ごとに書く

## 理由
- `Looks` は USD でよく使われるマテリアルのスコープの名前（`UsdUtilsGetMaterialsScopeName` の既定値）
- ルートが 1 つのときにその下に置けば、ファイルをそのまま参照・ペイロードしても、マテリアルが一緒に取り込まれる

検討したほかの案：
- 常に `/Looks` に置く：構造は一定だが、`defaultPrim` で参照したときにマテリアルが取り込まれない
- 常にすべてを 1 つのルート prim（ファイル名など）で包む：構造は一定になるが、Maya の階層と USD の階層の対応がずれ、#10 の出力も変わる
- shadingEngine の名前を使う：`SG` の付いた名前になり、ユーザーが付けた名前と離れる

## 影響
- ルートの数によって、マテリアルのパスが変わる（`/<root>/Looks/...` か `/Looks/...`）
- 名前が重なったマテリアル（同じシェーダーを 2 つの shadingEngine が使うなど）は `_1` で区別される
- この ADR の時点では `Material` の中身は空。シェーダーの変換は #14、テクスチャは #15 で入れる
