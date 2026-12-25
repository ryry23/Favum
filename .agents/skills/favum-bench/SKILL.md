---
name: favum-bench
description: >-
  Favum の遅延調査・ベンチ。scripts/bench.ps1、#[ignore] ベンチ追加、最適化比較、FAVUM_PERF ログ集計で使う。
---

# ベンチマーク

通常の検証は `docs/TESTING.md`。

## 実行と比較

```powershell
./scripts/bench.ps1                                  # 全ベンチ直列実行（release-fast）
./scripts/bench.ps1 -Filter decode_matrix            # 名前で絞り込み
./scripts/bench.ps1 -Profile release                 # 本番最適化で実行
./scripts/bench.ps1 -SaveBaseline before             # ベースライン保存（target/verification/bench/baselines/before.json）
./scripts/bench.ps1 -Compare before                  # ベースラインと自動比較（p50/total の増減率と FASTER/SLOWER 判定）
./scripts/bench.ps1 -RealDir "D:\Photos"             # 実フォルダシナリオ（FAVUM_BENCH_DIR）
./scripts/analyze-perf.ps1                           # FAVUM_PERF=1 で採取した最新 perf-*.jsonl を集計
./scripts/analyze-perf.ps1 -Path target\perf\... -Top 10
```

- 開発ツールは PATH に入れない（`scripts/bench.ps1` が `Use-FavumToolchain` を呼ぶ）。
- ベンチ同士の CPU / I/O 干渉を避けるため、`scripts/bench.ps1` は常に `--test-threads=1` で直列実行する。
- ログは `target/verification/bench/日時/bench.log` と構造化結果 `results.json` に保存される。
- デバッグビルドの数値は最適化なしのため判断基準にせず、`release-fast` または `release` で測る。

## 追加ルール

- 新しい外部クレート（`criterion` 等）は追加せず、`std::time::Instant` を使う。
- ベンチ関数は `#[test]` と `#[ignore]` を付け、通常の `./verify.ps1` ではスキップされるようにする。
- ウォームアップを必ず入れてから計測し、出力は 1 行で `BENCH <name>: n=<count> warmup=<w> avg=<ms>ms p50=<ms>ms p95=<ms>ms max=<ms>ms iqr=<ms>ms` 形式（必要に応じて `mp_s=` 等を末尾追加）に揃える。
- `WorkerBackend` を使うベンチでは `sleep` ポーリングではなく wake コールバック（`Condvar`）で待機する。
- 置き場所:
  - Application: `crates/favum-application/src/viewing/bench.rs`（`viewing/harness.rs` を流用）
  - Infrastructure: `crates/favum-infrastructure/src/bench.rs`
  - Presentation: 対象モジュールの `tests.rs` / `#[cfg(test)]`（例: `image_cache/tests.rs`, `nav_tree/model.rs`）
- 最適化の前後は同じ `-Profile` と `-Filter` で `-SaveBaseline` / `-Compare` を使い、`p50` / `p95` / `iqr` を比較する。
