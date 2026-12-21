# ミリ秒遅延の計測・ベンチマーク計画

状態: 導入済み（計測準備完了）

[計画一覧](README.md) · [検証手順](../TESTING.md) · [設計](../ARCHITECTURE.md)

## 目的

PixHive で発生するミリ秒レベルの遅延（レイヤーをまたいだ待機・並列度・無駄仕事、および大量・大容量ファイル／フォルダ）について、推測ではなく実測で原因区間を特定し、最適化の前後で同じ条件を比較できる計測手段を提供する。

## 方針・制約

- **新規依存は追加しない**: `criterion` や `tracing` などの外部クレートは入れず、`std::time::Instant` と標準ライブラリだけで実装する（`docs/TESTING.md` の方針に合わせる）。
- **通常ビルド・通常テストへの影響ゼロ**: 普段の `verify.ps1` の所要時間や通常実行時の動作を変えない。計測は明示的なコマンド・環境変数で有効化する。
- **層境界を壊さない**: Domain / Application に OS・ファイル出力を持ち込まない。計測ログの出力先は Infrastructure / Presentation の独立モジュール（`perf.rs`）に閉じ込め、gitignore 済みの `target/perf/` 配下に置く。
- **日本語表記**: 「フォルダ」を使用し、長音は付けない。

## 計測の2本柱（どちらも実際に動かす動的計測）

遅延の原因は「単体・並列処理が重い」のか「スレッド待ち・UI 反映・描画フレームが詰まっている」のかで対策が変わるため、2 種類に分ける。

### 1. 自動ベンチ（オフライン：画面なし・再現性重視）

`#[test] #[ignore]` 形式（案A）を採用し、`scripts/bench.ps1` で決まった入力を流して比較する。

- **Infrastructure 単体**（`crates/pixhive-infrastructure/src/bench.rs`）
  - 1920×1080 PNG / JPEG デコード（メモリ・`imaging::decode`）
  - 4K（3840×2160）PNG / JPEG デコード（サムネイル・表示用）
  - `fast_image_resize` 縮小
  - フォルダ走査（2,000 件の素の `read_dir` / 10,000 件の実 `filesystem::scan`）
- **Infrastructure × WorkerBackend シナリオ**（またぎ・大量／並列）
  - `bench_worker_covers_ttff_and_total`: 実 `WorkerBackend` に 30 フォルダ分の表紙走査とサムネイルデコードを投入し、**TTFF（最初の 1 枚）**と**全件完了時間**を計測（`display` レーン並列 vs `prefetch` レーン直列の比較付き）
  - `bench_worker_scroll_churn`: 高速スクロール相当の連続 `replace_images` を流し、実際に実行された件数と `waste_ratio`（無駄仕事率）を計測
  - `bench_real_folder_scenario`: `PIXHIVE_BENCH_DIR`（`bench.ps1 -RealDir`）指定時のみ、手元の重い実フォルダを読み取り専用で走査・表紙探索・先頭デコード計測
- **Application**（`crates/pixhive-application/src/viewing/bench.rs`）
  - 偽ポートでの大量項目反映（2,000 件）
  - 画像送り 200 ステップ

### 2. 実機ログ計測（オンライン：実画面・体感遅延の原因特定）

実操作中の遅延を「どの区間で何ミリ秒かかったか」に分解して JSONL（1 イベント 1 行）で記録する。

- **有効化方法**: 環境変数 `PIXHIVE_PERF=1`（再コンパイル不要。未設定時は `OnceLock<bool>` 判定のみで実質コストゼロ）。
- **出力先**: gitignore 済みの `target/perf/perf-<unix_ms>.jsonl`（`PIXHIVE_PERF_DIR` / `PIXHIVE_PERF_FILE` で変更可）
  - ワーカー側イベントと UI 側イベント（`src/main.rs` から sink 注入）が**同一の単調増加時刻 `ts_ms`** で 1 ファイルに出力される。
- **記録されるイベント**
  - `image_job`: `ahead`、`queue_ms`（投入→開始）、`decode_ms`（開始→完了）、`deliver_ms`（完了→`poll()` 反映）、`skipped`、`ok`、`w`/`h`、`path`
  - `cover_job`: `queue_ms`、`scan_ms`、`deliver_ms`、`found`、`path`
  - `folder_scan` / `tree_scan`: `scan_ms`、件数、`path`
  - `metadata_batch`: `ms`、件数、`completed`
  - `poll_batch`: `ms`、`events`（イベントあり、または 1ms 以上）
  - `ui_poll_sync`: `total_ms`、`poll_ms`、`accept_ms`、`sync_ms`、`images`、`spike`（16.6ms 超で `true`。4ms 以上を記録）

## 実行方法

```powershell
# 自動ベンチ全体（release-fast）
./scripts/bench.ps1

# 名前で絞り込み
./scripts/bench.ps1 -Filter bench_worker
./scripts/bench.ps1 -Filter bench_large_image
./scripts/bench.ps1 -Filter bench_scan_folder_10000

# 本番最適化で実行
./scripts/bench.ps1 -Profile release

# 実フォルダを読み取り専用で計測
./scripts/bench.ps1 -Filter bench_real_folder_scenario -RealDir "C:\path\to\heavy-folder"

# 実機ログ計測を有効化して起動（ログは target/perf/ に出力）
$env:PIXHIVE_PERF = "1"
.\target\release-fast\pixhive.exe
```

- 出力ログは `target/verification/bench/日時/bench.log` に保存される。
- 既存の `./verify.ps1` の既定動作には組み込まない。

## 決定事項

- 自動ベンチの置き場所: 案A（`#[test] #[ignore]` ＋ `scripts/bench.ps1`）
- 実機ログ計測の有効化方法: 実行時の環境変数（`PIXHIVE_PERF=1`）

## 入れないもの（方針）

- アプリ本体へのベンチ用 UI の追加。
- 通常の `./verify.ps1 -Fast` への重い実機 E2E ベンチの組み込み。
- 新規外部クレート（`criterion` / `tracing` 等）の追加。
