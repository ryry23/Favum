---
trigger: glob
description: ビルドとテストは PATH を汚さないポータブルな toolchain で行う。PowerShell スクリプトを編集するときに使う。
globs: "**/*.ps1"
---

# 開発環境

- ツールは gitignore 済みの `toolchain/` に置く。ユーザー PATH、マシン PATH、`~\.cargo`、WinGet、Docker、Visual Studio のビルドツールへ入れない。
- 取得は `./scripts/setup-toolchain.ps1`。載せるのは `scripts/toolchain.ps1` の `Use-FavumToolchain` だけ。同じ処理を `build.ps1` や `verify.ps1` へ書き戻さない。
- `Use-FavumToolchain` は継承した `CARGO_TARGET_DIR` を外し、成果物をワークスペースの `target` フォルダへ置く。
- GitHub Actions のランナーだけは、ワークフロー内の `rustup` を許す。
