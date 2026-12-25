# パフォーマンス・メモリ再計測と塵積改善計画

- 作成日: 2026-12-26
- 方針: 体感しにくいマイクロなロス（塵積）も見送らず、全項目を計測・改善する。
- 進捗運用: 各項目の完了時に `[x]` に更新し、バッチ単位で `./scripts/bench.ps1`（同じ `-Profile` / `-Filter`）で前後比較を記録する。

## ベースライン計測（`release-fast`）

ログ: `target/verification/bench/20261226-002706/bench.log`（28.89s、全項目 pass）

| ベンチ | n | avg | p50 | p95 | max | 備考 / 前回比（`20261225-221007`） |
| :--- | ---: | ---: | ---: | ---: | ---: | :--- |
| `app.next_image_200_steps` | 200 | 0.000ms | 0.000ms | 0.000ms | 0.000ms | — |
| `app.folder_loaded_2000_items` | 50 | 0.028ms | 0.026ms | 0.034ms | 0.086ms | — |
| `pres.image_cache_scroll_1000` | 100 | 0.029ms | 0.026ms | 0.042ms | 0.286ms | — |
| `infra.resize_1920x1080_to_320x180` | 30 | 3.752ms | 3.700ms | 5.032ms | 5.095ms | — |
| `infra.jpeg_decode_1920x1080` | 20 | 4.525ms | 4.607ms | 4.986ms | 5.093ms | — |
| `infra.imaging_decode_jpeg_file_thumb` | 20 | 6.561ms | 5.878ms | 9.927ms | 10.999ms | — |
| `infra.png_decode_1920x1080` | 20 | 18.772ms | 17.738ms | 21.152ms | 25.282ms | — |
| `infra.imaging_decode_png_file_thumb` | 20 | 20.677ms | 19.486ms | 26.898ms | 32.604ms | — |
| `infra.scan_folder_2000` | 10 | 1.039ms | 0.968ms | 1.502ms | 1.502ms | — |
| `infra.filesystem_scan_10000` | 5 | 10.930ms | 10.854ms | 11.376ms | 11.376ms | — |
| `infra.imaging_4k_png_thumb` | 8 | 69.598ms | 70.146ms | 72.247ms | 72.247ms | 前回 p50: 66.493ms（+5.5%） |
| `infra.imaging_4k_png_display` | 8 | 82.946ms | 82.618ms | 84.340ms | 84.340ms | 前回 p50: 80.730ms（+2.3%） |
| `infra.imaging_4k_jpeg_thumb` | 8 | 10.356ms | 10.369ms | 10.532ms | 10.532ms | 前回 p50: 19.019ms（-45.5%） |
| `infra.imaging_4k_jpeg_display` | 8 | 12.666ms | 12.491ms | 13.709ms | 13.709ms | 前回 p50: 14.183ms（-11.9%） |

- `infra.worker_cover_scan_30`: `ttff=2.646ms` / `total=26.942ms`
- `infra.worker_cover_decode_display_30`: `ok=30` / `ttff=6.103ms` / `total=36.895ms`
- `infra.worker_cover_decode_prefetch_12`: `ok=12` / `ttff=3.042ms` / `total=35.466ms`
- `infra.worker_scroll_churn`: `steps=20 final=10 executed=28 waste_ratio=2.80 total=172.915ms`
- `infra.real_folder_scenario`: `skipped`（`FAVUM_BENCH_DIR` 未指定）

> 既存ベンチ未カバーの領域: 動画フレーム梱包、CBZ/EPUB ページ送り、ホーム画面、サイドバー/ツリー、設定保存、RAW プレビュー。必要に応じて `#[ignore]` ベンチを追加して効果を確認する。

---

## バッチ A: 帯域・I/O の本丸（Infrastructure 優先度: 高）

- [x] **A-1 [高] 動画フレームの毎フレーム二重確保・ゼロ初期化・二重コピー解消**
  - 対象: `crates/favum-infrastructure/src/playback/reader.rs:514-549`, `mf.rs:116`, `video_stream.rs:92-100`
  - 現象: `sample_bytes` で新規 `Vec<u8>` 確保後、`pack_frame_with` がさらに `vec![0u8; total]` をゼロ初期化して全行コピー（パディング無しの通常ケースでも丸コピー）。
  - 案: `stride > 0 && stride as usize == row_bytes && bytes.len() >= total` のときはそのまま `truncate(total)` して再利用。それ以外もバッファプールで再利用。
- [x] **A-2 [高] CBZ/EPUB の `cached_frames` が毎ページ全ページ名 `Vec<String>` をクローン**
  - 対象: `crates/favum-infrastructure/src/document/mod.rs:125-131`, `archive.rs:36`, `epub.rs:33`
  - 現象: 使うのは `frames[frame]` の 1 要素だけなのに全件ディープクローン。
  - 案: `frames` を `Arc<[String]>` 化、または必要な 1 要素だけを取り出して返す。
- [x] **A-3 [高] RAW プレビューがファイル全体を `fs::read` して埋め込み JPEG を `to_vec()`**
  - 対象: `crates/favum-infrastructure/src/imaging/raw_preview.rs:28-36`, `mod.rs:143-150`
  - 現象: `metadata()` でも RAW 全体を読み、`decode_with_options` ではヘッダ解析も重複。
  - 案: `File` + `Seek` で IFD と対象 JPEG スライスだけを読む。`bytes_header` / `decode_bytes` の重複解析も統合。
- [x] **A-4 [高] フォルダ走査の `valid` + `clean` 全祖先 `symlink_metadata` 重複**
  - 対象: `crates/favum-infrastructure/src/filesystem/mod.rs:63-70, 95-106, 120, 162, 187, 250`, `os.rs:5, 29`
  - 現象: 深いパスで毎回全階層の `symlink_metadata` + `canonicalize` が重複。
  - 案: `clean` は `root` より上へ遡らないようにし、`visit` 内の検証済みパスには `scan_verified` 等で再検証を避ける。
- [x] **A-5 [高] フォルダ走査で `entry.file_type()` ではなく `entry.metadata()` を毎エントリ呼び出し**
  - 対象: `crates/favum-infrastructure/src/filesystem/mod.rs:132, 173, 199, 210-217, 258`
  - 実施結果: `scan_verified` で `file_type()` + `file_name()` 先行判定は 10,000 件画像フォルダで p50 `10.854ms → 12.014ms`（+10.7%）と悪化したため**取り込まず revert**。`natural_key_bytes` の分岐整理と合わせ `p50=9.933ms`（-8.5%）へ改善。
- [x] **A-6 [高] `natural_key` の不要なヒープ確保と最小 1 件探索のフルキー生成**
  - 対象: `crates/favum-infrastructure/src/filesystem/natural.rs:6-41`
  - 現象: 1 件ごとに `to_lowercase()`・`Vec`・`to_os_string()` を確保。`first_direct_image` / `first_image_or_child` でも毎回フル生成。
  - 案: ASCII はインプレース `to_ascii_lowercase()`、最小 1 件探索はゼロアロケ `natural_cmp`、タイブレーク用 `OsString` 複製を削減。
- [x] **A-7 [中] JPEG `fs::read` 前のファイルサイズ上限チェック**
  - 対象: `crates/favum-infrastructure/src/imaging/jpeg.rs:95-103`
  - 案: `File::open` → `file.metadata()?.len() > MAX_ALLOC`（＋`take(MAX_ALLOC + 1)`）で巨大ファイルを全読み前に弾く。

---

## バッチ B: 毎フレーム CPU・アロケーション・GPU メモリ（Presentation 優先度: 高〜中）

- [x] **B-1 [高] サイドバーのルート行が毎フレーム O(R²) 比較＋全ルート `Vec<PathBuf>` クローン**
  - 対象: `crates/favum-presentation/src/sidebar/mod.rs:20-38, 59-64`
  - 案: 呼び出し元で 1 回だけ重複ファイル名判定を計算して各行に渡す。
- [x] **B-2 [高] ホーム画面の仮想化と毎フレーム全 `bookmarks` / `roots` クローン解消**
  - 対象: `crates/favum-presentation/src/home/mod.rs:116-254`
  - 案: `browser/` と同様に可視行範囲のみ描画・`resolve`・`request_cover`・`cover_wanted` を行い、不要な `Vec<PathBuf>` / `PathBuf` クローンを削減。
- [x] **B-3 [高] `ImageCache::prepare_view` / `prepare` の毎フレーム最大 5 `HashSet` 構築と線形探索**
  - 対象: `crates/favum-presentation/src/image_cache/mod.rs:32-49, 167-279`
  - 案: 入力不変時の早期スキップ、`HashSet` 再利用、`current.contains` の置換、`CachedAnimation` の `total_frame_bytes` 事前計算。
- [x] **B-4 [高] アニメーション画像の CPU/GPU 二重保持とフルフレーム clone**
  - 対象: `crates/favum-presentation/src/image_cache/mod.rs:16-19, 77-84`, `image_pane/state.rs:11, 130-137`
  - 案: `RenderImage` 化後の生バイト列保持方針を見直し、`frame.rgba.clone()` と 2 倍保持を解消。
- [x] **B-5 [高] `ImageCache::resolve` のミス時 `PathBuf` クローン解消**
  - 対象: `crates/favum-presentation/src/image_cache/mod.rs:11-15, 125-159`
  - 実施: `ready_by_asset.is_empty()` 早期リターンを追加（借用キー化は C-1 の `Arc<Path>` と合わせて検討）。
- [x] **B-6 [中] `nav_tree` の定数高さ `Vec<f32>` 廃止と毎フレーム全 `Vec<NavRow>` 再構築の見直し**
  - 対象: `crates/favum-presentation/src/nav_tree/mod.rs:252-255`, `model.rs:60-71, 205-225`
  - 案: `idx * NAV_ROW` / `offset / NAV_ROW` の O(1) 計算化、可能ならツリー変更時のみ再構築。
- [x] **B-7 [中] `browser/mod.rs` の O(M×W) `missing.retain` と不要な `cx.notify()`**
  - 対象: `crates/favum-presentation/src/browser/mod.rs:70-78, 175-176, 199, 292-294`
  - 案: `HashSet` 化、`steps != 0` のみ `cx.notify()`、`with_capacity` 付与、`remember_offset` の変化時呼び出し。
- [x] **B-8 [中] `browser/tile.rs` & `layout/mod.rs` の毎タイル 1 要素 `Vec` 確保解消**
  - 対象: `crates/favum-presentation/src/browser/tile.rs:144, 149-153, 182-194, 232-254, 281-318`, `layout/mod.rs:5-30`
  - 案: `layout::fit_rect(w, h, ratio) -> [f32; 4]` を追加。`folder_tile` の `image_cache.read(cx)` 二重取得と毎フレーム `request_cover` / `PathBuf` クローンを削減。
- [x] **B-9 [中] `image_pane/media.rs` & `lib.rs` の動画再生中クローン・空キャッシュ `prepare`・フレーム複製**
  - 対象: `crates/favum-presentation/src/image_pane/media.rs:20-27`, `lib.rs:316-320`
  - 実施: `ImageCache::is_empty()` で空キャッシュ時の `present`/`prepare` をスキップし、`media_error_overlay` 分離で clippy `too_many_lines`（既存）を解消。`MediaSnapshot` 借用化・`frame.as_ref().clone()` は `Arc<Vec<u8>>` / `RenderImage` API 制約のため維持（必要なら別設計）。
- [x] **B-10 [中] 状態未変化時の不要な `cx.notify()` 削減**
  - 対象: `crates/favum-presentation/src/tab_strip/mod.rs:102-125`, `title_bar.rs:272-281, 423-429`, `home/mod.rs:344-350`, `nav_tree/mod.rs:283-290`
  - 案: 各更新メソッドから `changed: bool` を返し、`true` のときだけ `cx.notify()`。

---

## バッチ C: Application / Domain 塵積一掃（優先度: 高〜塵積）

- [x] **C-1 [高] `request_images()` / `LoadingCoordinator::replace()` の毎度 `HashSet` 再構築・全件クローン・O(M×C)**
  - 対象: `crates/favum-application/src/viewing/update.rs:195-210`, `loading/mod.rs:34-42, 126-140`
  - 案: `ImageRequest` のパス `Arc<Path>` 化、`wanted` 再利用、変化判定先行、`to_vec()` 二重保持解消。
- [x] **C-2 [高] `settle()` の毎 `poll()` `folder` / `media_path` 無条件クローン解消**
  - 対象: `crates/favum-application/src/viewing/visit/mod.rs:450-467`
  - 案: キャッシュ存在・`needs_open` を `&Path` で事前判定。
- [x] **C-3 [高] `apply_media_snapshot()` の不要な `snapshot.path.clone()`**
  - 対象: `crates/favum-application/src/viewing/media.rs:254-260`
  - 案: `Accepted::Ended` 時だけ取得する。
- [ ] **C-4 [高] `Effect::ReadMetadata` の `ImageList` 全件ディープクローン解消**
  - 対象: `crates/favum-application/src/viewing/visit/mod.rs:502-514`
  - 案: 既存の `Arc<FolderContents>` または `Arc<[Image]>` で共有。
- [ ] **C-5 [高] `save_settings()` の `AppSettings` 全体フルクローン削減（Infra 側含む）**
  - 対象: `crates/favum-application/src/viewing/update.rs:16-36`, `crates/favum-infrastructure/src/persistence/mod.rs:163, 212-215`
  - 案: 借用 DTO（`SettingsDtoRef<'a>`）と `save` での参照受け渡し／ダーティ合体。
- [ ] **C-6 [中] `BrowserState::contents` / `covers` の上限なし肥大化と `hand_over` 全件移送**
  - 対象: `crates/favum-application/src/browsing/mod.rs:134-150`
  - 案: 件数上限／LRU 退避または `Model` 側共有キャッシュ化。
- [ ] **C-7 [中] `ClosedTab` の `BrowserState` / `metadata` / `units` 丸ごと保持**
  - 対象: `crates/favum-application/src/viewing/background_tabs/mod.rs:29, 212-222`
  - 案: 閉じる際に最小復元情報へ縮約。
- [x] **C-8 [中] `NavigationHistory.entries` の上限導入**
  - 対象: `crates/favum-domain/src/navigation/mod.rs:25-29`
  - 案: `MAX_HISTORY` 上限と `VecDeque` 化。
- [x] **C-9 [中] `TreeCache.branches` の上限とライブラリ削除時の掃除**
  - 対象: `crates/favum-application/src/viewing/tree.rs:7-10`, `service.rs:219-239`
  - 案: `remove_library` で該当ルート配下を削除し、必要なら上限設定。
- [ ] **C-10 [中] `FolderContents::index_of()` の毎回全件線形スキャン**
  - 対象: `crates/favum-application/src/browsing/mod.rs:69-105`
  - 案: 一定件数超で `HashMap` / `OnceLock` 索引を利用。
- [ ] **C-11 [中] `tree_folders()` の毎回 `Vec<PathBuf>` クローン解消**
  - 対象: `crates/favum-application/src/viewing/queries.rs:139-148`
  - 案: `&[PathBuf]` を返す。
- [x] **C-12 [中] `neighbors()` の不要な `visited: Vec<usize>` と O(radius²) 探索解消**
  - 対象: `crates/favum-application/src/viewing/state.rs:106-154`
  - 案: `with_capacity` と円周範囲計算で `visited` を撤廃。
- [ ] **C-13 [中] `preview_target()` の比較前 `PathBuf` クローン解消**
  - 対象: `crates/favum-application/src/viewing/preview.rs:36-45`, `tab.rs:193-210`
- [x] **C-14 [低] `display_units()` の `with_capacity` 欠如**
  - 対象: `crates/favum-domain/src/viewing/display_unit.rs:10-28`
- [x] **C-15 [低] `settle()` の `metadata.clone()` 解消**
  - 対象: `crates/favum-application/src/viewing/visit/mod.rs:495`
- [ ] **C-16 [低] `local_step()` + `restore_image()` の二重線形探索解消**
  - 対象: `crates/favum-application/src/viewing/tabs/mod.rs:150-175, 202-207`
- [ ] **C-17 [低] 存在確認・長さ取得だけの `Arc<FolderContents>` clone 解消**
  - 対象: `crates/favum-application/src/viewing/queries.rs:47-49, 106-112`, `update.rs:151-158`
- [ ] **C-18 [低] `recompute_units()` の背面タブ遅延再計算**
  - 対象: `crates/favum-application/src/viewing/update.rs:230-237`
- [ ] **C-19 [低] `execute_shelf_or_tab_command` を所有値で受け取り `PathBuf` move**
  - 対象: `crates/favum-application/src/viewing/update.rs:365-395`
- [ ] **C-20 [低] `cover_image()` / `tab_label()` / `error()` の毎度所有型確保解消**
  - 対象: `crates/favum-application/src/viewing/queries.rs:64-66, 131-138, 164-169`
- [x] **C-21 [塵積] `align_root()` の O(N²) 重複排除を `HashSet` 化**
  - 対象: `crates/favum-domain/src/shelf.rs:94-101`
- [ ] **C-22 [塵積] `TabState` の `remember` + `record_image` 二重 clone と `nav.arrived` 借用化**
  - 対象: `crates/favum-application/src/viewing/tab.rs:56-60, 76-82, 104-145`
- [x] **C-23 [塵積] `record_position()` の二重 `retain()` 統合**
  - 対象: `crates/favum-application/src/viewing/media.rs:58-63`
- [ ] **C-24 [塵積] `media_neighbor()` の選択位置キャッシュ**
  - 対象: `crates/favum-application/src/viewing/media.rs:181-189`
- [x] **C-25 [塵積] `MediaState::accept()` の不要な `error.clone()`**
  - 対象: `crates/favum-application/src/viewing/media.rs:132-136`
- [x] **C-26 [塵積] `reveal_current()` の事前 clone 解消**
  - 対象: `crates/favum-application/src/viewing/model.rs:133-143`
- [x] **C-27 [塵積] `NavExpand::expand_root()` / `reveal()` の不要 clone**
  - 対象: `crates/favum-application/src/settings/nav.rs:43-50, 64-72`
- [x] **C-28 [塵積] `request_cover()` の `pending_covers.contains` + `insert` 二重検索**（既に `insert` のみで判定済み）
  - 対象: `crates/favum-application/src/viewing/update.rs:171-180`
- [ ] **C-29 [塵積] `push_closed()` の `Vec::remove(0)` を `VecDeque` 化**
  - 対象: `crates/favum-application/src/viewing/background_tabs/mod.rs:256-267`
- [x] **C-30 [塵積] `close_tab` の `Closed::LastOne` での `visit::suspend` 二重呼び出し削除**
  - 対象: `crates/favum-application/src/viewing/tabs/mod.rs:78-82`
- [ ] **C-31 [塵積] `snapshot_active()` の重複ルックアップ整理**
  - 対象: `crates/favum-application/src/viewing/restore/mod.rs:94-95`

---

## バッチ D: 残りの低・塵積（Infrastructure / Presentation）

### Infrastructure
- [ ] **D-1 [中] 非 JPEG の二重オープンと `guess_format` 重複解消**
  - 対象: `crates/favum-infrastructure/src/imaging/mod.rs:161-179, 208-246`
- [ ] **D-2 [中] BMP 下から上スキャンの `BufReader::seek` スラッシング・二重行バッファ解消**
  - 対象: `crates/favum-infrastructure/src/imaging/raster.rs:69-77, 208-227`, `row_binner.rs:176`
- [ ] **D-3 [中] 縮小**前**の `apply_orientation` を縮小**後**へ移動**
  - 対象: `crates/favum-infrastructure/src/imaging/jpeg.rs:155-157`, `mod.rs:255`
- [x] **D-4 [中] `fast_image_resize::Resizer::new()` のスレッドローカル再利用**
  - 対象: `crates/favum-infrastructure/src/imaging/raster.rs:36`, `document/pdf.rs:134`
- [ ] **D-5 [中] `cover_pool` の `Mutex<mpsc::Receiver>` を `async_channel` 化し古い `epoch` をスキップ**
  - 対象: `crates/favum-infrastructure/src/background/workers.rs:146-195`
- [ ] **D-6 [中] `WorkerBackend` のジョブ毎 `thread::spawn` を常駐軽量プール化**
  - 対象: `crates/favum-infrastructure/src/background/mod.rs:198-206, 315-372`
- [x] **D-7 [中] `ImagePool::replace` の `HashSet::with_capacity` と空キュー `notify_all()` 回避**
  - 対象: `crates/favum-infrastructure/src/background/image_pool.rs:16-39`
- [x] **D-8 [中] `document` 拡張子・`is_image_name` の `to_ascii_lowercase()` 排除と ZIP `Vec::with_capacity`**
  - 対象: `crates/favum-infrastructure/src/document/mod.rs:64-112`, `archive.rs:63-100`, `epub.rs:202-209`
- [ ] **D-9 [中] `document::cache::insert_cached_index` の 64 件超過時全 `clear()` を改善**
  - 対象: `crates/favum-infrastructure/src/document/cache.rs:107-112`
- [ ] **D-10 [中] `playback::worker` の 8ms 毎 `snapshot()` クローンと `publish_if_changed` 先行差分判定**
  - 対象: `crates/favum-infrastructure/src/playback/worker.rs:23-24, 128`, `state.rs:44-61`
- [ ] **D-11 [中] `playback` 音声サンプルのスクラッチ再利用・`VecDeque::extend` 改善・`resize` 化**
  - 対象: `crates/favum-infrastructure/src/playback/reader.rs:451-501`, `mf.rs:100-120`, `audio_stream.rs:84-99`, `sync.rs:146`
- [x] **D-12 [塵積] `RowBinner::sum` の `u64` → `u32` 化・`run_lens` 除算削減・`bin_rows` ゼロ初期化回避**
  - 対象: `crates/favum-infrastructure/src/imaging/row_binner.rs:9-10, 18-21, 30-53, 176`
  - 実施: `run_lens` を除算ゼロ化（`sum: u64` は 32768×32768→1×1 極端縮小時のオーバーフロー防止のため維持）。
- [ ] **D-13 [塵積] `exif_thumb` の `BufReader` 化とゼロ初期化回避**
  - 対象: `crates/favum-infrastructure/src/imaging/exif_thumb.rs:55-96`
- [x] **D-14 [塵積] `gif::decode_gif_animated` の `MAX_ALLOC` 超過前 `shrink` 回避**
  - 対象: `crates/favum-infrastructure/src/imaging/gif.rs:42-52`
- [x] **D-15 [塵積] `raw_preview::parse_ifd` の小 `Vec` スタック化**
  - 対象: `crates/favum-infrastructure/src/imaging/raw_preview.rs:52-53, 87-109, 148`
- [ ] **D-16 [塵積] `imaging` 拡張子判定の線形走査（18 要素）高速化**
  - 対象: `crates/favum-infrastructure/src/imaging/mod.rs:42-60`
- [x] **D-17 [塵積] `WorkerBackend::poll` の空イベント時 `queue` ロック回避**
  - 対象: `crates/favum-infrastructure/src/background/mod.rs:403-419`
- [x] **D-18 [塵積] `header_list` の `thread::spawn` しきい値引き上げ（例: 16〜32 枚未満は単一スレッド）**
  - 対象: `crates/favum-infrastructure/src/background/workers.rs:202-219`
- [x] **D-19 [塵積] `prefetching = false` 時の `notify_all()` → `notify_one()`**
  - 対象: `crates/favum-infrastructure/src/background/mod.rs:125, 155`
- [ ] **D-20 [塵積] `WorkerBackend` の `scope` を `Arc<Path>` 化**
  - 対象: `crates/favum-infrastructure/src/background/mod.rs:51-57`
- [ ] **D-21 [塵積] `epub::manifest` の `&str` 化・`percent_decode` の `%` 不在時 `Cow::Borrowed`・`pdf::outline` の `with_capacity` と `file.metadata()`・`archive` の `BufReader`**
  - 対象: `crates/favum-infrastructure/src/document/epub.rs:64, 73-91, 141-163`, `archive.rs:18, 76-82`, `pdf.rs:27, 69-70, 165-204`
- [ ] **D-22 [塵積] `playback` の `cover::extract_cover` 二重 `metadata` 解消・`native_subtype` 遅延評価・`configure_audio` 逐次生成・`Volume` の不要 `snapshot.clone()`**
  - 対象: `crates/favum-infrastructure/src/playback/cover.rs:23-26`, `reader.rs:39-48, 116-117, 160-161, 205-221`, `worker.rs:106-110`
- [x] **D-23 [塵積] `persistence` の `exists()` + `read_to_string()` 二重 syscall 解消と `canonical_roots` の `HashSet` 化**
  - 対象: `crates/favum-infrastructure/src/persistence/mod.rs:184-199`, `dto.rs:8-17`
- [ ] **D-24 [塵積] `os::open_in_explorer` の `/select,` 再検査 `to_string_lossy()` 解消**
  - 対象: `crates/favum-infrastructure/src/filesystem/os.rs:13`
- [ ] **D-25 [塵積] `background/timings.rs` の取りこぼし掃除と `FAVUM_PERF=1` 時キー軽量化**
  - 対象: `crates/favum-infrastructure/src/background/timings.rs:51-85`, `mod.rs:134-143`

### Presentation
- [x] **D-26 [低] `ImageCache` の `HashMap`/`HashSet` 閾値 `shrink_to_fit`**
  - 対象: `crates/favum-presentation/src/image_cache/mod.rs:20-28, 241-257`
- [x] **D-27 [低] `ImageCache::accept()` の線形 `entries.contains(&req)` を `ready.insert` 戻り値で代替**
  - 対象: `crates/favum-presentation/src/image_cache/mod.rs:71-106`
- [ ] **D-28 [低] `nav_item::nav_id()`（SipHash）の同一行 2〜3 回計算を 1 回に集約**
  - 対象: `crates/favum-presentation/src/nav_tree/mod.rs:47, 100, 135`, `sidebar/mod.rs:106, 134`
- [ ] **D-29 [低] `seek_bar/preview.rs` の要求再構築・再 `resolve()`・3 `Vec` スタック配列化**
  - 対象: `crates/favum-presentation/src/seek_bar/mod.rs:390-405`, `preview.rs:29-31, 88-90`
- [ ] **D-30 [低] `handle_key_down` の毎キー `current_folder.cloned()` 解消**
  - 対象: `crates/favum-presentation/src/input.rs:208`
- [x] **D-31 [低] `handle_mouse_up` の非ドラッグ時 `track_tab` / `seek.update` スキップ**
  - 対象: `crates/favum-presentation/src/input.rs:163-169`
- [ ] **D-32 [低] `command()` の no-op 時 `cx.notify()` / 不要な `title_bar` 更新削減**
  - 対象: `crates/favum-presentation/src/lib.rs:206-300`
- [ ] **D-33 [低] `menus/` の毎フレーム `target.clone()` / `recent` クローン / `wrapped_path` キャッシュ**
  - 対象: `crates/favum-presentation/src/menus/mod.rs:73, 179`, `parts.rs:25-32`
- [ ] **D-34 [低] `breadcrumb_segments` の `(root, current)` キャッシュ**
  - 対象: `crates/favum-presentation/src/browser/mod.rs:22-48`, `breadcrumb.rs:41-66, 112-123`
- [ ] **D-35 [低] `file_name_parts` / `full_path`（遅延化） / `display_name` / `media_time_label` の毎フレーム文字列確保削減**
  - 対象: `crates/favum-presentation/src/ui.rs:15-24`, `sidebar/mod.rs:69`, `nav_tree/mod.rs:88-91`, `volume.rs:300`
- [x] **D-36 [塵積] 距離閾値判定の不要な `.sqrt()` 除去**
  - 対象: `crates/favum-presentation/src/home/state.rs:38`, `window.rs:28`
- [ ] **D-37 [塵積] `image_pane/mod.rs` の `groups.insert(0, ...)` と空アニメ分岐、`sticky_nav_items` の一時 `Vec` 削減**
  - 対象: `crates/favum-presentation/src/image_pane/mod.rs:116, 201`, `state.rs:124`, `nav_tree/model.rs:26-38, 89-145`
- [ ] **D-38 [塵積] `render()` の `poll_and_sync()` を必要契機へ絞る検討**
  - 対象: `crates/favum-presentation/src/lib.rs:331-365, 451-479`

---

## 検証・前後比較ログ

| バッチ | 実行日 | コマンド / プロファイル | 主な変化 |
| :--- | :--- | :--- | :--- |
| Baseline | 2026-12-26 | `scripts/bench.ps1` (`release-fast`) | 本計画冒頭のベースライン表を参照 |
| Batch A | 2026-12-26 | `scripts/bench.ps1 -Filter bench_scan_folder_10000` (`release-fast`) | `filesystem_scan_10000`: p50 `10.854ms → 9.933ms`（-8.5%）、avg `10.930ms → 9.975ms`、max `11.376ms → 10.268ms`（A-5 の `file_type`+`file_name` 先行判定は `12.014ms` へ悪化したため revert） |
