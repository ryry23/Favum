---
trigger: glob
description: Application のポート、コマンド、#[path] 分割。crates/pixhive-application を編集するときに使う。
globs: "**/crates/pixhive-application/src/**/*.rs"
---

# Application

操作、状態、要求の採否を扱う。GUI、ファイル形式、スレッド実装を知らない。

- 閲覧状態を変える入口は `ViewerCommand`。表示単位は `DisplayUnit`、設定は `Settings`。
- `std::fs`、`std::thread`、`gpui`、`rfd`、`image::ImageReader`、`pixhive_infrastructure`、`pixhive_presentation` を書かない。`use std::{fs` も同じ。
- `BackgroundPort` は一つに保つ。能力別ポートへ分けない。
- `ImageCache` は Presentation の型。ここへ移さない。

`tabs.rs`、`visit.rs`、`restore.rs`、`background_tabs.rs` は `service.rs` の `#[path]` 子モジュール。`viewing/mod.rs` へ移すと `ViewerService` の非公開フィールドに届かない。届かせるためにフィールドを `pub` にしない。

```rust
// service.rs に残す
#[path = "tabs.rs"]
mod tabs;
```
