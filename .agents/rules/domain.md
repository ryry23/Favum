---
trigger: glob
description: Domain は表示ルールだけを持つ。crates/favum-domain を編集するときに使う。
globs: "**/crates/favum-domain/src/**/*.rs"
---

# Domain

表示単位、循環、起点内のパス照合、履歴の現在位置だけを扱う。

置いてよい依存は、標準ライブラリのパスと比較だけ。次を書かない。

- 機械検査済み（`crates/favum-domain/tests/architecture.rs`）：`favum_application`、`favum_infrastructure`、`favum_presentation`、`gpui`、`rfd`、`image::ImageReader`、`std::fs`、`std::thread`
- レビュー確認：`eframe`、`egui`

```rust
// 悪い: Domain がファイルを読む
let bytes = std::fs::read(path)?;

// 良い: 組み合わせだけを返す
pub(crate) fn display_units(mode: DisplayMode, metadata: &[ImageMetadata]) -> Vec<DisplayUnit>
```
