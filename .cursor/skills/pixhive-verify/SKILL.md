---
name: pixhive-verify
description: PixHive の検証と開発環境。Rust、スクリプト、依存、起動処理を変更したとき、納品前、verify.ps1、テスト、ビルド、整形、toolchain、cargo の準備を求められたときに使う。PATH へツールを入れない。
---

# 検証

手順の詳細は `docs/TESTING.md`。画面を操作しなくても判断できる動作は Rust テストに置く。

## 環境

開発ツールはユーザーやマシンの PATH に入れない。Docker、WinGet の Rustup、システムの MinGW、Visual Studio のビルドツールは入れない。GitHub Actions のランナーだけは、捨てる環境なので `rustup` をその場で入れる。

ローカルの置き場はリポジトリ内の `toolchain/`。`.gitignore` でコミットしない。`./scripts/setup-toolchain.ps1` がそこへ Rust（GNU、rustfmt、Clippy）、WinLibs GCC、`fxc.exe` を置く。2回目は揃っていれば何もしない。`build.ps1` と `verify.ps1` は、そのフォルダがあるとき実行中のプロセスだけに載せる。

`cargo.exe` が無いときは、システムへ入れずに `./scripts/setup-toolchain.ps1` を実行してから検証する。

## 実行

- Rust を変えたら `./verify.ps1`。差分から範囲を選ぶ。テストのあと Clippy は `--no-deps` で自パッケージだけを見て、警告をエラーにする。依存の release ビルドはテストと共有する。
- 共有層、依存、起動処理、スクリプト、未知の変更は全件。Presentation だけなら画面なしの Presentation テスト。Infrastructure だけなら Infrastructure と Application。
- ドキュメントだけならビルドしない。
- リリース前は `./verify.ps1 -Scope All`。

## 報告

範囲、Rust テスト件数、ビルドの有無、未確認事項だけを書く。詳細ログは `target/verification/` に残し、会話へ貼らない。

スクリーンショットは見た目の変更か失敗の調査に限る。入力変換、状態遷移、配置計算は画面なしのテストで見る。

## 片付け

検証用の一時実行ファイルと、更新時に退避した旧版の EXE を削除する。`dist/PixHive.exe` は残す。使用中の EXE は強制終了しない。削除できなければその旨を伝え、次回に再確認する。

構造を変えたら `tests/architecture.rs` の依存方向と、Application の偽ポートのテストを残す。`git diff --check` は `verify.ps1` が実行する。ビルド生成物、キャッシュ、開発ツール用の一時ファイルはコミットしない。
