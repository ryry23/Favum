---
trigger: glob
description: Domain は表示ルールだけを持つ。crates/pixhive-domain を編集するときに使う。
globs: "**/crates/pixhive-domain/src/**/*.rs"
---

# Domain

表示単位、循環、起点内のパス照合、履歴の現在位置だけを扱う。

置いてよい依存は、標準ライブラリのパスと比較だけ。次を書かない。

- `pixhive_application`、`pixhive_infrastructure`、`pixhive_presentation`
- `gpui`、`eframe`、`egui`、`rfd`、`image::ImageReader`
- `std::fs`、`std::thread`

```rust
// 悪い: Domain がファイルを読む
let bytes = std::fs::read(path)?;

// 良い: 組み合わせだけを返す
pub(crate) fn display_units(mode: DisplayMode, metadata: &[ImageMetadata]) -> Vec<DisplayUnit>
```
