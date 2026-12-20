---
name: pixhive-verify
description: >-
  PixHive の検証と開発環境。Rust、スクリプト、依存、起動処理を変更したとき、納品前、verify.ps1、テスト、ビルド、整形、toolchain、cargo、リリースの準備を求められたときに使う。PATH へツールを入れない。
---

# 検証

手順、範囲、画面確認、配布は `docs/TESTING.md`。

- 開発ツールは PATH に入れない。`cargo` が無いときは `./scripts/setup-toolchain.ps1`。
- 変更後は `./verify.ps1`。ドキュメントだけならビルドしない。リリース前は `./verify.ps1 -Scope All`。
  - `-Scope`: `Auto`（既定）/ `All` / `Presentation` / `Infrastructure` / `Docs`
  - 主なスイッチ: `-PlanOnly`、`-SkipBuild`、`-Fast`、`-ReleaseFast`
- 報告は範囲、Rust テスト件数、ビルドの有無、未確認事項だけ。詳細ログは会話へ貼らない。
- `dist/PixHive.exe` は残す。実行中の `PixHive.exe` が実装・ビルドの阻害になる場合はタスクキルしてよい。
