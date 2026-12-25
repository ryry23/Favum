---
name: favum-bench
description: >-
  Favum の遅延調査・ベンチ。scripts/bench.ps1、#[ignore] ベンチ追加、最適化比較、FAVUM_PERF ログ集計で使う。
---

# ベンチマーク

通常の検証は `docs/TESTING.md`。開発ツールは PATH に入れない（`scripts/bench.ps1` が `Use-FavumToolchain` を呼ぶ）。

## 用途別の実行ガイド

| 用途 | 実行コマンド |
| --- | --- |
| 変更前のベースライン保存 | `./scripts/bench.ps1 -SaveBaseline before` |
| 変更後の自動比較（全体） | `./scripts/bench.ps1 -Compare before` |
| 特定領域だけ素早く比較 | `./scripts/bench.ps1 -Filter <名> -Compare before` |
| 本番最適化（LTO 込み）で確認 | `./scripts/bench.ps1 -Profile release -Filter <名>` |
| 手元の実フォルダで計測 | `./scripts/bench.ps1 -Filter bench_real_folder -RealDir "D:\Photos"` |
| 実アプリ操作のボトルネック集計 | `./scripts/analyze-perf.ps1`（最新 `target/perf/perf-*.jsonl` を自動集計） |

### 対象領域ごとの `-Filter` 一覧

| 調べたい領域 | `-Filter` に渡す名前 |
| --- | --- |
| 画像デコード 1080p（JPEG/PNG/WebP/EXIF回転） | `bench_image_decode_matrix_1080p` |
| 画像デコード 4K（JPEG/PNG） | `bench_image_decode_matrix_4k` |
| アニメ GIF デコード | `bench_gif_animated_decode` |
| リサイズ・BGRA 変換 | `bench_resize_and_bgra` |
| 書籍（CBZ / EPUB / PDF） | `bench_document_`（個別は `cbz` / `epub` / `pdf`） |
| フォルダ走査・自然順ソート | `bench_filesystem_scan` / `bench_natural_sort` |
| ワーカー（カバー走査・デコード・スクロール負荷） | `bench_worker_` |
| Application 状態遷移 | `bench_folder_open` / `bench_next_image` |
| Presentation（ImageCache / nav_tree Sticky） | `bench_image_cache` / `bench_nav_tree` |

### 実アプリ計測（`FAVUM_PERF=1`）の手順

1. 環境変数を付けて起動・操作する：
   ```powershell
   $env:FAVUM_PERF = "1"
   .\target\release\favum.exe
   Remove-Item Env:FAVUM_PERF
   ```
2. 出力された `target/perf/perf-*.jsonl` を集計する：
   ```powershell
   ./scripts/analyze-perf.ps1                # 最新ログの集計（Top 5）
   ./scripts/analyze-perf.ps1 -Top 10        # 遅いファイル上位 10 件
   ./scripts/analyze-perf.ps1 -Json          # 機械処理向け JSON 出力
   ```

## 計測・比較の原則

- `scripts/bench.ps1` は CPU / I/O 干渉を避けるため常に `--test-threads=1` で直列実行する。
- ログは `target/verification/bench/日時/bench.log`、構造化結果は `results.json`、ベースラインは `target/verification/bench/baselines/<name>.json` に保存される。
- デバッグビルドの数値は判断基準にせず、`release-fast` または `release` で測る。
- 最適化の前後は同じ `-Profile` と `-Filter` で実行し、`p50` / `p95` とあわせて `iqr`（ばらつき）を確認する（`-Compare` の既定閾値は ±3%、`-ThresholdPct` で変更可）。

## ベンチ追加ルール

- 新しい外部クレート（`criterion` 等）は追加せず、`std::time::Instant` を使う。
- ベンチ関数は `#[test]` と `#[ignore]` を付け、通常の `./verify.ps1` ではスキップされるようにする。
- ウォームアップを必ず入れてから計測し、出力は 1 行で `BENCH <name>: n=<count> warmup=<w> avg=<ms>ms p50=<ms>ms p95=<ms>ms max=<ms>ms iqr=<ms>ms` 形式（必要に応じて `mp_s=` 等を末尾追加）に揃える。
- `WorkerBackend` を使うベンチでは `sleep` ポーリングではなく wake コールバック（`Condvar`）で待機する。
- 置き場所:
  - Application: `crates/favum-application/src/viewing/bench.rs`（`viewing/harness.rs` を流用）
  - Infrastructure: `crates/favum-infrastructure/src/bench.rs`
  - Presentation: 対象モジュールの `tests.rs` / `#[cfg(test)]`（例: `image_cache/tests.rs`, `nav_tree/model.rs`）
