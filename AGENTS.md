# 開発エージェント向け方針

このリポジトリ全体に適用する。仕様の本文は `docs/` に置く。レイヤーごとの禁止は `.cursor/rules/`、検証と製品制約の手順は `.cursor/skills/` に置く。

PixHive は、起動・フォルダ移動・スクロールの応答性を優先する Windows 用の画像ビューアー。

## 常に守ること

- 変更前に Git の差分を確認し、ユーザーの作業を上書きしない。
- 相談は実装しない。記録する案は `docs/plans/` に置き、明示的な実装依頼のあとでコードを変える。
- 操作や保存が変わる実装では `docs/SPEC.md` を更新し、操作方法が変わるときは README も更新する。用語を増やすときは先に `docs/GLOSSARY.md`。
- 新しい明示的なユーザー指示を優先する。このファイルを仕様変更の禁止理由にしない。
- リモート公開・push は依頼されたときだけ行う。

## 入り口

- 画面と操作は `docs/SPEC.md`。計画の状態は `docs/plans/README.md`。用語は `docs/GLOSSARY.md`。依存は `docs/ARCHITECTURE.md`。検証の範囲は `docs/TESTING.md`。
- Rust の整形は `rustfmt.toml` と `cargo fmt`。警告は `verify.ps1` の Clippy。開発ツールは PATH に入れず、`scripts/setup-toolchain.ps1` で gitignore 済みの `toolchain/` へ置く。
