---
trigger: glob
description: Application のポート、コマンド、モジュール分割。crates/favum-application を編集するときに使う。
globs: "**/crates/favum-application/src/**/*.rs"
---

# Application

操作、状態、要求の採否を扱う。GUI、ファイル形式、スレッド実装を知らない。

- 表示単位は `DisplayUnit`、設定は `Settings`。
- 機械検査済み（`crates/favum-domain/tests/architecture.rs`）：`std::fs`、`std::thread`、`gpui`、`rfd`、`image::ImageReader`、`favum_infrastructure`、`favum_presentation` を書かない（`use std::{fs` も同じ）。
- `BackgroundPort` は原則一つに保つ（分割する場合は責務とテスト容易性の理由を示す）。
- `ImageCache` は Presentation の型。ここへ移さない。
- 状態を変える入口は `ViewerCommand`（`execute`）と `poll`。例外は描画が起点の要求である `request_images`、`request_cover`、`remember_offset` だけ。増やすときはこの一覧を更新する。
- `Effect` の flush は `new`／`execute`／`poll` の出口、または描画起点の公開メソッド（`request_images`、`request_cover`）と `refresh_folder` で行う。
- 新しい状態は `Model` に直接足さず、関係する集約（`Tabs`、`MediaState`、`PreviewState`、`TreeCache` など）に入れる。集約のフィールドは非公開にし、メソッドで操作する。添字の計算のような純粋な処理は集約のメソッドにして、単体テストを付ける。
- `ViewerService` に `Deref` を付けない。
- 表示文言（既定タブ名・エラー文言）を直書きせず、`TabKind` や `ViewerError` の型で公開して Presentation の `text.rs` で文言化する（新規追加時は `Option<String>` 等の文字列型ではなく、文言を持たない型付き API を増やす）。

`tabs/`、`visit/`、`restore.rs`、`background_tabs.rs` は `viewing/mod.rs` 配下の通常モジュール（`#[path]` 不使用）。`Model` のフィールドは `pub(super)` にして同じ `viewing` モジュール内から参照し、`pub` にはしない。
