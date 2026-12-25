---
name: favum-verify
description: >-
  Favum の検証と開発環境。Rust、スクリプト、依存、起動処理を変更したとき、納品前、verify.ps1、テスト、ビルド、整形、toolchain、cargo、リリースの準備を求められたときに使う。PATH へツールを入れない。
---

# 検証

手順、範囲、画面確認、配布は `docs/TESTING.md`。

- 開発ツールは PATH に入れない。`cargo` が無いときは `./scripts/setup-toolchain.ps1`。
- 実行コマンドは用途ごとに使い分ける（正本は `docs/TESTING.md`）：
  | 場面 | コマンド |
  | --- | --- |
  | 実装中の反復確認 | `cargo test -p <crate> <filter>`（最小実行） |
  | コミット前・PR 前 | `./verify.ps1 -Fast`（dev プロファイル、release ビルドなし） |
  | ドキュメントのみ変更時 | `./verify.ps1 -Scope Docs`（`diff --check` と選択テストのみ、Cargo 不使用） |
  | 最適化動作のローカル確認 | `./verify.ps1 -ReleaseFast` |
  | リリース前・明示依頼時 | `./verify.ps1 -Scope All` |
  - `-Scope`: `Auto`（既定）/ `All` / `Presentation` / `Infrastructure` / `Docs`
  - 主なスイッチ: `-PlanOnly`、`-SkipBuild`、`-Fast`、`-ReleaseFast`
- UI目視、クリーンPC起動、署名、OS/GPUドライバ依存確認はコミット条件に含めない。未実施なら未検証の項目として報告する。実画面確認の時期と範囲は `docs/TESTING.md`。
- 検証結果の報告は範囲、Rust テスト件数、ビルドの有無、未検証の項目に絞り、詳細ログは会話へ貼らない（完了報告全体の項目は `AGENTS.md` に従う）。
- 実行中の `Favum.exe` が実装・ビルドの阻害になる場合はタスクキルしてよい。
