---
trigger: glob
description: 仕様・計画・用語の更新。docs か README を編集するときに使う。
globs: "**/docs/**/*.md, **/README.md"
---

# 仕様と計画

- 実装済みの操作の入口は `docs/SPEC.md`。本文はそこからリンクする文書。未合意の案は `docs/plans/`。状態は `docs/plans/README.md` の一覧だけで管理する。
- 完了したら計画書を消し、現行仕様へ移す。完了した計画を別作業の理由にしてやり直さない。
- 操作と保存形式が変わらない構成変更では、仕様の本文を触らない。型のファイル位置は `docs/ARCHITECTURE.md`。
