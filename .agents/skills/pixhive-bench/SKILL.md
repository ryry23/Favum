---
name: pixhive-bench
description: >-
  PixHive のミリ秒遅延調査とベンチマーク。scripts/bench.ps1 の実行、#[ignore] ベンチの追加、
  最適化の前後比較を求められたときに使う。新規依存は入れない。
---

# ベンチマーク

計画は `docs/plans/PERFORMANCE_BENCHMARK.md`、通常の検証は `docs/TESTING.md`。

## 実行

```powershell
./scripts/bench.ps1                        # 全ベンチ実行（release-fast）
./scripts/bench.ps1 -Filter bench_png      # 名前で絞り込み
./scripts/bench.ps1 -Profile release       # 本番最適化で実行
```

- 開発ツールは PATH に入れない（`scripts/bench.ps1` が `Use-PixHiveToolchain` を呼ぶ）。
- ログは `target/verification/bench/日時/bench.log` に保存される。
- デバッグビルドの数値は最適化なしのため判断基準にせず、`release-fast` または `release` で測る。

## 追加ルール

- 新しい外部クレート（`criterion` 等）は追加せず、`std::time::Instant` を使う。
- ベンチ関数は `#[test]` と `#[ignore]` を付け、通常の `./verify.ps1` ではスキップされるようにする。
- 出力は 1 行で `BENCH <name>: n=<count> avg=<ms>ms p50=<ms>ms p95=<ms>ms max=<ms>ms` 形式に揃える。
- 置き場所:
  - Application: `crates/pixhive-application/src/viewing/bench.rs`（`viewing/harness.rs` を流用）
  - Infrastructure: `crates/pixhive-infrastructure/src/bench.rs`
- 最適化の前後は同じ `-Profile` と `-Filter` で実行して p50 / p95 / max を比較する。
