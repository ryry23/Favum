---
trigger: glob
description: Rust の整形と、このリポジトリの命名。src の Rust を編集するときに使う。
globs: "**/*.rs"
---

# Rust

- 整形は `rustfmt.toml` と `cargo fmt` だけ。桁を手で揃えない。
- 検証は `pixhive-verify` スキルに従う。
- 名前は `docs/GLOSSARY.md` に合わせる。設定は `Settings`。見開きの組は `DisplayUnit`。タブは `TabState`、選択中は `tab`、背面は `BackgroundTabs`。`Page`、`Book`、`Session`、`Listing`、`Preferences` は使わない。
- `unsafe` は OS のウィンドウ操作と、`infrastructure/playback` の Media Foundation と音声出力に限る。ブロックの直前に、ハンドルの出どころとスレッドを書いた `SAFETY` コメントを置く。
- テストは対象の実装の隣に置く。複数ファイルにまたがる操作だけ `viewing/tests.rs` に残す。
