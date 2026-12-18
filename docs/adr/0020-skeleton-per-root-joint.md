# 0020. ルート joint ごとに Skeleton を作り、スキンするメッシュとの共通の親を SkelRoot にする

- 状態：採用
- 日付：2026-12-18

## 状況
#16 で、Maya の joint の階層を UsdSkel の `Skeleton` にする。次のことを決める必要がある。

- どの joint をまとめて 1 つの `Skeleton` にするか
- `Skeleton` を USD の階層のどこに置き、joint を `joints` にどう書くか
- `bindTransforms`（バインドしたときのワールド行列）と `restTransforms`（ローカル行列）を何から作るか
- `SkelRoot` をどこに置くか。UsdSkel では、スキンするメッシュと `Skeleton` が同じ `SkelRoot` の下に無いとスキンされない。また `SkelRoot` は入れ子にできない

Maya では：
- joint の階層は transform の階層の中にあり、メッシュとは別のグループに置かれることが多い（`|character|root_joint` と `|character|geo|body` など）。簡単なシーンでは、joint とメッシュがどちらもワールド直下にある
- skinCluster は、`matrix[i]` につないだ joint のバインド時のワールド行列の逆行列を `bindPreMatrix[i]` に持つ。joint 自身も `bindPose` にバインド時のワールド行列を持つ（無いこともある）

## 決定
- **Skeleton の単位**：親が joint でない joint（ルート joint）と、その下の joint を 1 つの `Skeleton` にする。joint の下の joint 以外の transform は、今の位置に置いた子 prim として書き、joint には追従しない（警告する）
- **置き場所**：`Skeleton` はルート joint の場所に、ルート joint の名前で置く（ルート joint の `Xform` の代わり）。`Skeleton` 自身には変換を付けない
- **`joints`**：ルート joint からの相対パス（`joint1`、`joint1/joint2`）。親を先に並べる。名前は ADR 0015 と同じく ASCII の識別子に直し、兄弟の間で重なれば `_1` を付ける
- **`bindTransforms`**：skinCluster の `bindPreMatrix[i]` の逆行列。どの skinCluster にもつながっていない joint は、joint の `bindPose`、それも無ければ今のワールド行列。skinCluster によってバインドの姿勢が違うときは、最初の skinCluster の値を使って警告する
- **`restTransforms`**：ファイルに保存された joint のローカル行列（今の姿勢）
- **SkelRoot**：ルート joint と、その joint を使う skinCluster が変形するメッシュの、いちばん近い共通の親の transform を `SkelRoot` にする（`Xform` の代わりに `SkelRoot` 型で書く）
  - 共通の親が無い（ワールド直下で分かれる）ときは、いちばん上に `SkelRoot` という名前の prim を作り、関係するルートの prim をその下に入れる
  - `SkelRoot` の下にさらに `SkelRoot` になるはずの transform があるときは、外側だけを `SkelRoot` にする

## 理由
- ルート joint ごとにまとめれば、skinCluster の有無に関係なく、Maya の joint の階層がそのまま 1 つの `Skeleton` になる
- `Skeleton` をルート joint の場所に置けば、ルート joint の `restTransforms` がそのまま親の transform からのローカル行列になり、親の transform（グループの移動など）も反映される
- `bindPreMatrix` は、スキンの計算に実際に使われる値なので、メッシュとバインド時の姿勢が必ず合う
- 共通の親を `SkelRoot` にすれば、Maya の階層を変えずに済む。変えるのは、共通の親が無いときだけにとどまる

検討したほかの案：
- skinCluster ごとに `Skeleton` を作る：スキンに使われない joint が書かれず、1 つの階層が複数の `Skeleton` に分かれる
- `Skeleton` を 1 つの親の下にまとめ、joint の階層の外に置く：ルート joint の親の変換を別に計算して付ける必要がある
- いつもいちばん上に `SkelRoot` を作る：構造は一定になるが、Maya の階層と USD の階層がずれる
- `restTransforms` に `bindPose` を使う：ファイルの姿勢（アニメーションの無いシーンで作り込んだポーズ）が失われる

## 影響
- joint の階層を持つシーンでは、ルート joint の場所の prim が `Xform` ではなく `Skeleton` になり、その下の joint は prim にならない
- 共通の親が無いシーンでは、いちばん上に `SkelRoot` が増え、prim のパスが変わる（`/pCube1` → `/SkelRoot/pCube1`）
- joint の下にメッシュを置いて（親子付けで）動かしているシーンは、そのメッシュが joint に追従しない
- メッシュと `Skeleton` の関連付け（`skel:skeleton`）、`jointIndices`・`jointWeights` は #17 で入れる
