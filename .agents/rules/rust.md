---
trigger: glob
description: Rust の整形と、このリポジトリの命名。Rust ファイルを編集するときに使う。
globs: "**/*.rs"
---

# Rust

- 整形は `rustfmt.toml` と `cargo fmt` だけ。桁を手で揃えない。
- 検証は `favum-verify` スキルに従う。
- 大きさの目安は、ファイルの本体（テストを除く）が 400 行、テストモジュールが 300 行、1 つの型の `impl` を置くファイルが 3 ファイルまで（定数定義だけのファイル、ベンチ、表駆動テストは無理に分割しなくてよい）。関数は 80 行を分割検討の目安とし、120 行を機械検査の上限とする。超えたら責務ごとに分ける。ファイルを分けない理由があれば先頭のコメントに書く。テストモジュールが超えたら `<module>/tests.rs` に出す。
- lint はルートの `Cargo.toml` の `[workspace.lints]` で管理し、各クレートで `[lints] workspace = true` を使う。抑止は `#[expect(lint, reason = "...")]` だけを使い、`#[allow(...)]` は使わない。関数の長さ上限（120 行）は `clippy::too_many_lines`（閾値はルートの `clippy.toml`）で検査する。
- 世代、要求 ID、閲覧世代は `ids.rs` の newtype で受け渡す。`u64` に戻すのは保存形式と表示の直前だけ。
- クレートをまたぐエラーに `String` を使わない。境界では `ViewerError` を使う。Infrastructure の内部ではモジュールごとのエラー enum を使ってよい。
- 同じ事実を 2 つのフィールドに持たない。
- 名前は `docs/GLOSSARY.md` に合わせる。設定は `Settings`。見開きの組は `DisplayUnit`。タブは `TabState`、選択中は `tab`、背面は `BackgroundTabs`。`Page`、`Book`、`Pagination`、`Session`、`Listing`、`Preferences`、`files`（業務モデル名として）は使わない。
- `unsafe` は OS のウィンドウ操作（`presentation/window.rs`）、`.exe` アイコン取得（`infrastructure/exe_icon.rs`）、スレッド優先度設定（`infrastructure/background/priority.rs`）、`infrastructure/playback` の Media Foundation・音声出力・動画サムネイル取得、およびテスト用のアロケーション計測（`alloc_counter.rs`）に限る。ブロックの直前に、ハンドルの出どころとスレッドまたは不変条件を書いた `SAFETY` コメントを置く。
- テストは対象の実装の隣に置く。複数ファイルにまたがる操作だけ `viewing/tests/` に残す。
