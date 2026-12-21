---
trigger: glob
description: Rust の整形と、このリポジトリの命名。Rust ファイルを編集するときに使う。
globs: "**/*.rs"
---

# Rust

- 整形は `rustfmt.toml` と `cargo fmt` だけ。桁を手で揃えない。
- 検証は `pixhive-verify` スキルに従う。
- 大きさの目安は、ファイルの本体（テストを除く）が 400 行、関数が 80 行（組み立て関数は 120 行）、テストモジュールが 300 行、1 つの型の `impl` を置くファイルが 3 ファイルまで。超えたら責務ごとに分ける。ファイルを分けない理由があれば先頭のコメントに書く。テストモジュールが超えたら `<module>/tests.rs` に出す。
- lint はルートの `Cargo.toml` の `[workspace.lints]` で管理し、各クレートで `[lints] workspace = true` を使う。抑止は `#[expect(lint, reason = "...")]` だけを使い、`#[allow(...)]` は使わない。関数の長さは `clippy::too_many_lines`（閾値はルートの `clippy.toml` で `too-many-lines-threshold = 120`）で検査する。
- 世代、要求 ID、閲覧世代は `ids.rs` の newtype で受け渡す。`u64` に戻すのは保存形式と表示の直前だけ。
- クレートをまたぐエラーに `String` を使わない。境界では `ViewerError` を使う。Infrastructure の内部ではモジュールごとのエラー enum を使ってよい。
- 同じ事実を 2 つのフィールドに持たない。
- 名前は `docs/GLOSSARY.md` に合わせる。設定は `Settings`。見開きの組は `DisplayUnit`。タブは `TabState`、選択中は `tab`、背面は `BackgroundTabs`。`Page`、`Book`、`Session`、`Listing`、`Preferences` は使わない。
- `unsafe` は OS のウィンドウ操作と、`infrastructure/playback` の Media Foundation と音声出力に限る。ブロックの直前に、ハンドルの出どころとスレッドを書いた `SAFETY` コメントを置く。
- テストは対象の実装の隣に置く。複数ファイルにまたがる操作だけ `viewing/tests.rs` に残す。
