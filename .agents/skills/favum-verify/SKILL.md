---
name: favum-verify
description: >-
  Favum の検証・開発環境。Rust/スクリプト/依存の変更、verify.ps1、テスト、ビルド、整形、toolchain、cargo、リリース準備で使う。
---

# 検証

詳細（プロファイル・実画面シナリオ・配布・CI）は `docs/TESTING.md`。

- PATH へ入れない。`cargo` が無いときだけ `./scripts/setup-toolchain.ps1`。
- 用途別コマンド（`-Scope`: `Auto` / `All` / `Presentation` / `Infrastructure` / `Docs`、他: `-PlanOnly` / `-SkipBuild` / `-Fast` / `-ReleaseFast`）：
  | 場面 | コマンド |
  | --- | --- |
  | 反復確認 | `cargo test -p <crate> <filter>` |
  | コミット・PR 前 | `./verify.ps1 -Fast` |
  | 文書のみ | `./verify.ps1 -Scope Docs` |
  | 最適化確認 | `./verify.ps1 -ReleaseFast` |
  | リリース前 | `./verify.ps1 -Scope All` |
- UI目視・実機・署名等はコミット条件外。未実施は報告する。詳細ログは会話へ貼らず、完了報告は `AGENTS.md` に従う。
- 阻害になる `Favum.exe` はタスクキル可。
