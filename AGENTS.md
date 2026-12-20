# 開発エージェント向け方針

仕様の本文は `docs/`。レイヤーの禁止や編集ルールは `.agents/rules/`。画面制約は `pixhive-product`、検証は `pixhive-verify`（`.agents/skills/`）。

- 変更前に Git の差分を確認し、ユーザーの作業を上書きしない。
- 相談は実装しない。案は `docs/plans/` に置き、明示的な実装依頼のあとでコードを変える。
- 操作や保存が変わる実装では、`docs/SPEC.md` の該当文書を更新する。用語やコード名を追加・変更するときは先に `docs/GLOSSARY.md`。
- 日本語では「フォルダ」と書き、長音を付けない。
- 新しい明示的なユーザー指示を優先する。このファイルを仕様変更の禁止理由にしない。
- リモート公開・push は依頼されたときだけ行う。
- 画面と操作の入口は `docs/SPEC.md`。計画は `docs/plans/README.md`。用語は `docs/GLOSSARY.md`。依存は `docs/ARCHITECTURE.md`。検証は `docs/TESTING.md`。
- 開発ツールは PATH に入れない。
- Git は `C:\Program Files\Git\cmd\git.exe` を使う。
