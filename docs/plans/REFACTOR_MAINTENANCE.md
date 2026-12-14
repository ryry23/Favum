# 保守のための構成見直し

[計画一覧・状態](README.md) · [用語](../GLOSSARY.md) · [現在の設計](../ARCHITECTURE.md) · [用語を揃えた記録](STRUCTURE.md)

機能、操作、保存形式は変えない。ファイルを型の責務と一致させ、次の変更で開く場所が一つに決まるようにする。性能の段階3c、タブの共有キャッシュ、永続化の拡張は混ぜない。

完了（2026-12-15）。四段階とも反映済み。操作と保存形式は変えていない。段階3のあと `render` は入力と部品の配置が中心で、画像の組み立ては `image_pane.rs` に移したため、`presentation/input.rs` は分けていない。

名前は用語集に合わせる。新しい型を増やすときは、先に用語集へ載せてからコードを置く。依存方向は Presentation → Application → Domain、Infrastructure → Application のまま。`tests/architecture.rs` を維持する。

各段階の終わりに `./verify.ps1 -Scope All` を通す。テストの期待値を変えたら、移動ではなく挙動の変更なのでそこで止める。画面の見た目は変えないので、実画面の確認はしない。

## いま偏っている場所

着手前（2026-12-14）の行数。

| ファイル | 行数 | 実際に入っているもの |
|---|---|---|
| `background_tabs.rs` | 441 | `BackgroundTabs` 自体は約15行。残りは `TabState` の画像表示と、`ViewerService` のタブ操作・復元 |
| `service.rs` | 471 | 起動、保存、フォルダ移動、コマンドの振り分け、結果の採用 |
| `presentation/mod.rs` | 497 | 入力の優先順位、要求辺、画像ペインの組み立て、左ナビ以降の画面接続 |
| `image_cache.rs` | 429 | 展開結果の受領、表示の確定、先読み予算、要求辺の使い回し |
| `viewing/tests.rs` | 635 | 上記すべてのテスト |

`ImageCache` は一つのマップを共有しているので、この計画では分割しない。受領、確定、予算、使い回しを別型にすると、同じマップの受け渡しが増える。

## 段階1. `background_tabs.rs` を型と一致させる

`BackgroundTabs` に残すのは、背面タブの列、背面で開くフォルダの待ち行列、そのクリアだけ。

`TabState` に移す（`tab.rs`）。

- 現在フォルダの内容、表示中の画像パス、`record_image`、一覧項目から画像表示を始める `view`

`ViewerService` のメソッドとして `viewing/tabs.rs` に移す。型は増やさない。

- タブ数、位置からの取得、入れ替え、並べ替え、選択、閉じる
- 画像の復元、同一フォルダ内の戻る、一覧項目を開く、背面フォルダの待ち行列
- `snapshot` と `Restore`（`viewing/restore.rs`）。再起動時の復元はこのファイルだけが知る

`service.rs` の `execute` は、今どおりコマンドをこれらのメソッドへ渡す。呼び出し関係は変えない。

完了の目安は、`background_tabs.rs` に `impl ViewerService` と `impl TabState` が残っていないこと。

## 段階2. フォルダ移動と結果の採用を `service.rs` から分ける

`service.rs` に残すのは、生成、保存、選択中タブの参照、コマンドの振り分け。

`viewing/visit.rs` に、`ViewerService` のメソッドとして移す。

- 移動の開始、フォルダを開く、訪問結果の採用、世代の切り替え、読み込みの中断
- `poll` のうち、訪問・フォルダ取得・ヘッダーの分岐。画像結果を返す部分は `service.rs` に残し、そこからこちらの分岐を呼ぶ

`execute` の分岐表は `service.rs` に残す。移動の手順そのものをマッチの中へ書き戻さない。

## 段階3. 画面の組み立てを `presentation/mod.rs` から分ける

`mod.rs` に残すのは、入力の優先順位（メニュー、全画面、Esc、コマンドへの変換）と、各部品を一つの画面へ置くこと。

`presentation/image_pane.rs` に移す。

- 要求辺の計算、表示単位と先読みの要求、`ImageCache` への確定と準備、画像の配置と描画
- 左右端クリックの判定は、今の `edge_command` とテストをこのファイルへ一緒に移す

左ナビ、メニュー、タイトルバー、ウィンドウ操作は、すでにある `sidebar.rs`、`browser.rs`、`menus.rs`、`title_bar.rs`、`window.rs` のままにする。入力のクロージャをこの段階でさらに分割しない。段階3のあと `render` がまだ入力と組み立ての両方で大きいときだけ、入力変換を `presentation/input.rs` に分ける。

## 段階4. テストを移した実装の隣へ置く

断言は変えない。移したメソッドのテストだけを、対応するファイルの `tests` モジュールへ移す。`viewing/tests.rs` には、コマンドの振り分けと、複数のファイルにまたがる操作だけを残す。

## ドキュメント

段階ごとに `docs/ARCHITECTURE.md` の、移動した型がどのファイルにあるかを更新する。`docs/SPEC.md` と `README.md` は、操作や保存が変わらないので触らない。用語が増えた段階だけ `docs/GLOSSARY.md` を先に更新する。

## 完了

四段階のあと、次が成り立っていればこの計画は完了。

- タブの列は `BackgroundTabs`、タブの操作と復元はそれぞれのファイル、フォルダ移動の採用は `visit.rs`、画像ペインは `image_pane.rs` にある。
- `ViewerService` と `presentation/mod.rs` は振り分けと接続に限られる。
- 既存テストの期待値が同じで、`verify.ps1 -Scope All` が通る。
