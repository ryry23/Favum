# アーキテクチャ

責務の分離・依存方向・主要モジュール配置の正本。仕様の入口は [SPEC.md](SPEC.md)、用語は [GLOSSARY.md](GLOSSARY.md)、検証は [TESTING.md](TESTING.md)。

目次: [レイヤー構成と依存規則](#レイヤー構成と依存規則) / [起動処理とビルドプロファイル](#起動処理とビルドプロファイル) / [モジュール配置](#モジュール配置) / [主要な処理フロー](#主要な処理フロー)

## レイヤー構成と依存規則

Cargo workspace で 4 クレートとルートバイナリ（`src/main.rs`、`favum`）に分割し、Clean Architecture の依存規則を適用する。表示には GPUI を使用する。

```text
Presentation ──→ Application ──→ Domain
                       ↑
Infrastructure ────────┘

src/main.rs：具体的な実装を生成して接続する Composition Root
```

- **Domain**：外側レイヤー、GPUI、画像ライブラリ、ファイル操作に依存しない。
- **Application**：Domain と自ら定義するポートに依存する。GUI・ファイル形式・スレッド実装を知らない。
- **Infrastructure**：Application のポートを実装する。Presentation には依存しない。
- **Presentation**：Application と Domain を参照し、Infrastructure を直接呼ばない。
- 依存方向の回帰検査は `crates/favum-domain/tests/architecture.rs`（`gpui::` 禁止、`crate::{..}` 展開、`super::super::` 解決を含む）で自動検証する。

## 起動処理とビルドプロファイル

- `src/main.rs` が `ViewerService`、`WorkerBackend`、`FileSettingsStore` を接続し、`WindowStateStore`（`infrastructure/window_state.rs`）経由でウィンドウ状態を復元・保存する。
- `build.rs` は Windows の配布 EXE へ `assets/favum.ico` と Common Controls 6.0 マニフェストを埋め込む。
- ビルドプロファイルは `dev`（`debug = "line-tables-only"`）、`release-fast`（`release` 継承、`lto = false`、`codegen-units = 16`）、`release`（`opt-level = "s"`、`strip = true`、`lto = "fat"`、`codegen-units = 1`）の 3 区分。`image` / `jpeg-decoder` / `zune-jpeg` / `zune-core` / `fast_image_resize` / `png` / `fdeflate` / `simd-adler32` / `crc32fast` / `image-webp` / `gif` / `weezl` / `tiff` / `hayro`（`hayro-interpret`・`hayro-syntax`・`vello_cpu`） / `flate2` / `miniz_oxide` / `zip` は全区分で `opt-level = 3`。`panic = "abort"` は使わない。

## モジュール配置

### `crates/favum-domain/src/`

| パス | 責務 |
| --- | --- |
| `shelf.rs` | `Shelf`（本棚）：`bookmarks` / `roots` / `recent` をまとめて保持 |
| `media.rs` | 音声・動画拡張子の判定（`is_audio` / `is_video`） |
| `image/mod.rs` | `Image` / `ImageList` / `ImageMetadata` |
| `navigation/mod.rs` | 起点・パス構成要素の照合、`NavigationHistory`、`HistoryEntry`、`Step` |
| `viewing/mod.rs`, `viewing/display_unit.rs` | `DisplayMode` / `DisplayUnit` / 表示単位の組み合わせと循環移動 |

### `crates/favum-application/src/`

| パス | 責務 |
| --- | --- |
| `ids.rs` | `Epoch` / `VisitId` / `PreviewId` / `OpenId` の newtype |
| `effect.rs`, `error.rs`, `ports/mod.rs`, `view_model.rs` | `Effect`、`ViewerError`、`BackgroundPort` 等、`ViewModel` |
| `browsing/mod.rs`, `loading/mod.rs`, `navigation/mod.rs` | `BrowserState`（`hand_over`）、読み込み制御、`Navigation` |
| `settings/mod.rs`, `settings/nav.rs` | `AppSettings`（`MEDIA_POSITION_LIMIT = 200`）、`NavExpand` |
| `viewing/service.rs` | `ViewerService`（生成・保存・選択中タブ参照・コマンド振り分け。`Deref` なし） |
| `viewing/model.rs`, `viewing/state.rs`, `viewing/modal.rs`, `viewing/queries.rs`, `viewing/update.rs` | `Model`、`ViewerState`、`Modal`、参照ヘルパ、状態更新（`MAX_PENDING_COVERS = 8`） |
| `viewing/tab.rs`, `viewing/tab_content.rs`, `viewing/media.rs`, `viewing/tree.rs`, `viewing/preview.rs` | `TabState`（`label` / `record_image`）、`TabContent`、`MediaState`、ツリー状態、`PreviewState` |
| `viewing/background_tabs/{mod,tests}.rs` | `Tabs`（非選択タブ配列・`active`・`mru`・背面オープン待ち行列） |
| `viewing/tabs/{mod,open}.rs`, `viewing/tabs/tests/` | `suspend → Tabs 操作 → activate / reveal_current / save` の段取り、新規タブ処理 |
| `viewing/visit/mod.rs`, `viewing/visit/tests/` | 移動開始・訪問結果採用・世代切替・読み込み中断 |
| `viewing/restore/{mod,tests}.rs` | 再起動時のスナップショットと復元 |
| `viewing/harness.rs`, `viewing/bench.rs`, `viewing/tests/` | テスト用偽ポート、ベンチ、シナリオテスト群 |

### `crates/favum-infrastructure/src/`

| パス | 責務 |
| --- | --- |
| `runtime.rs`, `window_state.rs`, `exe_icon.rs`, `bench.rs`, `perf.rs` | 実行補助、`window.ron` 読み書き、`.exe` 埋め込みアイコン取得、計測 |
| `background/{mod,workers,image_pool,priority,timings,tests}.rs` | `WorkerBackend`、デコードワーカー（2〜4 本）・`COVER_WORKERS`（2 本）・独立プレビューワーカー（1 本）、重複排除キュー、バックグラウンド低優先度化 |
| `filesystem/{mod,natural,os,tests}.rs` | フォルダ走査、自然順比較、Explorer 起動・OS 連携 |
| `imaging/{mod,header,jpeg,raster,row_binner,exif_thumb,gif,raw_preview,tests}.rs` | 画像ヘッダー解析・デコード・縮小（`fast_image_resize`）・JPEG 縮小展開・行縮小・EXIF サムネイル・GIF アニメ・RAW プレビュー・BGRA 変換 |
| `document/{mod,epub,archive,pdf,cache,tests}.rs` | EPUB / ZIP・CBZ / PDF（`hayro`）フレーム取得、`PDF_CACHE` / `ZIP_CACHE` / `EpubIndex` キャッシュ |
| `playback/{mod,state,worker,reader,reader_config,audio,audio_meta,audio_stream,video_stream,video_thumb,mf,sync,engine,mpv_engine,mpv_ffi,fallback,cover,reader_tests}.rs` | Media Foundation / WASAPI 再生スレッド、`Playback`、任意の `libmpv-2.dll` 動的ロードフォールバック、音声カバー画像・メタデータ・動画サムネイル抽出、環境別 `Engine` |
| `persistence/{mod,dto,tests}.rs` | `app-settings.ron`（1000ms デバウンス、旧 `settings.ron` フォールバック）および旧 DTO 互換変換 |

### `crates/favum-presentation/src/`

| パス | 責務 |
| --- | --- |
| `lib.rs` | ルート `Viewer`（生成・コマンド振り分け・`poll_and_sync`・`forward`） |
| `input.rs`, `command_reset.rs`, `keymap/{mod.rs,tests/}` | 入力優先順位、一時状態リセット判定（`Reset` / `reset_for`）、キー割り当て表 |
| `layout/{mod,tests}.rs`, `theme/{mod,palettes}.rs`, `ui.rs`, `icons.rs`, `text.rs`, `volume.rs`, `window.rs`, `perf.rs`, `licenses.rs` | 純粋な矩形・座標計算（`Frame` 等）、配色トークンとパレット、共通 UI・アイコン・テキスト・音量・ウィンドウ操作・ライセンス表示 |
| `title_bar.rs`, `breadcrumb.rs`, `nav_item.rs`, `folder_card.rs` | タイトルバー、パンくずバー、ナビ項目共通計算、一覧/ホーム共用フォルダカード |
| `tab_strip/{mod,metrics,preview}.rs` | タブ幅計算・ドラッグ（ホーム固定）・ツールチップ・プレビュー更新と描画 |
| `sidebar/{mod,state}.rs`, `nav_tree/{mod,model,chrome}.rs` | サイドバー見出し/状態、ツリー行生成・追従・Sticky Scroll（`mod.rs` + `model.rs`）・アクションバー（`chrome.rs`） |
| `home/{mod,state}.rs` | ホーム画面（ブックマーク・ライブラリのグリッドとドラッグ並び替え） |
| `browser/{mod,state,tile}.rs` | サムネイル一覧、グリッド計算、空一覧表示、タイル描画 |
| `image_pane/{mod,state,media}.rs` | 画像ペイン要求枠・配置（`Placement`）・先読み要求・描画・メディア表示 |
| `seek_bar/{mod,preview}.rs` | 共用フッター・シークバー入力/描画・プレビュー描画 |
| `image_cache/{mod,tests}.rs` | `ImageCache`（1 GiB 上限、`current` / `displayed` 分離、`resolve` 再利用、GPU アトラス解放） |
| `menus/{mod,parts,submenus,target,target_menus,tests}.rs` | 三本線メニュー、右クリックメニュー群、サブメニュー、ターゲット判定 |

## 主要な処理フロー

### 表示・先読み・キャッシュ
- `Viewer::poll_and_sync` と容量 1 の `async-channel` でバックグラウンド完了通知を受け、アイドル時の定周期ポーリングは行わない。一覧表示中は連続到着するサムネイル通知を短時間（32ms）で合流し、フルフレーム再描画と GPU アップロードの連打を抑える（画像閲覧中は即時反映）。
- `ImageCache` は読み込み要求（`current`）と確定済み表示（`displayed`）を分離し、`present` で全件完了時に一括確定する。ウィンドウサイズ変更時は描画前に `ImageCache::resolve` で保持済みキーを再利用判定する。
- 表示用と先読み用の区別は Application（`ViewerService::request_images` → `replace_images(display, prefetch)`）が決める。結果チャネルは表示用が容量 8・先読み用が容量 2 で、未回収の先読みが表示結果を止めず、一覧サムネイルのバッチ受け入れでもワーカーが詰まらない。
- タブプレビューは独立ワーカー 1 本（待機枠 1 件）。完了後に `window.drop_image` で不要画像を解放する。

### フォルダ移動・タブ・画面切り替え
- 移動要求・採用・世代切替・中断は `viewing/visit/mod.rs` が管理する。最新の移動要求が成功してから一覧・設定・読み込み世代を更新し、ツリー走査世代も進めて上書きを防ぐ。
- `ViewerService.model.tab` に選択中 `TabState`、`background_tabs::Tabs` に非選択タブ配列・`active`・`mru`・背面待ち行列を保持する。ナビ開閉は `ViewerService` がタブ間で共有する。
- 走査結果は `BrowserState::hand_over` で切り替え先へ引き継ぐ。仮タブは待ち行列上の要求を表示に載せ、完了で本内容に差し替える（保存はしない）。
- 全画面状態は GPUI ウィンドウから取得し、タブには保存しない。画像配置と入力判定は同じ `left`/`top` を使う。動画・音声の前後移動は `ViewerService` が同じタブのパスを差し替え、世代とパス一致の準備完了通知で再生状態を引き継ぐ。
