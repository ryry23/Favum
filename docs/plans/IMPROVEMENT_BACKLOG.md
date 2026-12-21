# 改善計画書

[計画一覧・状態](README.md) · [現行仕様](../SPEC.md) · [設計](../ARCHITECTURE.md) · [検証](../TESTING.md)

2026-12-21 作成・同日更新。現行コード・ドキュメント・検証スクリプトの棚卸しで見つかった改善点を、実施優先順位ごとにまとめた計画。§1〜§3・§5 および §4 の一部は完了済み。新機能アイディアは対象外とする。

## 優先順位

1. **ドキュメント** — 仕様・実装間の食い違い解消と計画書の整理
2. **バグ・安全性** — 機能不具合、クラッシュ／UB、`unsafe` 寿命、境界チェック、保存・競合
3. **UI / デザイン・操作性** — 崩れ・誤動作・不整合・トークン統一・ツールチップ
4. **アーキテクチャ・パフォーマンス** — キャッシュ、再パース、描画副作用、責務・重複整理
5. **残り** — テスト空白の補完、検証スクリプト／CI の整理、細かな保守改善

---

## 1. ドキュメント（完了）

実装と仕様のどちらを正とするかを決め、文書間の矛盾を解消する。すべて反映済み（`56f5e3a` / `cb05211`）。

| 項目 | 箇所 | 内容 |
| --- | --- | --- |
| サムネイル間隔の統一 | `docs/GLOSSARY.md:44` / `docs/UI.md:11, 78, 95` / `crates/pixhive-application/src/settings/mod.rs:9` | `12px` 記載と `6px` 記載・実装（`THUMBNAIL_GAP = 6`）が混在。どちらかに揃える |
| アクセント色・フッター色の統一 | `docs/UI.md:68, 84, 92` / `docs/NAV.md:11, 17` / `docs/VIEW.md:17, 21` / `theme.rs` | `#C9B8A8`・`#D6C3B3`・`#A8B5C4` が混在。フッター背景・境界・トラック色も `VIEW.md` と `theme.rs` が不一致 |
| サイドバー選択中クリックの挙動 | `docs/UI.md:70` / `docs/VIEW.md:8` / `docs/NAV.md:14-15` | 「開閉トグル」（現行実装）と「開いていても閉じない」の矛盾を解消 |
| 「現在のフォルダへ移動」の有効条件 | `docs/NAV.md:12` / `nav_tree/mod.rs:302` / `sidebar/mod.rs:9-19` | 「一覧画面では無効」の記載と、一覧でも有効な実装を揃える |
| 動画・音声の自動再生仕様 | `docs/UI.md:81` / `docs/VIEW.md:12` / `docs/SPEC.md:23` | 「開いた直後は停止」の記載と、自動再生・続きから再開の実装を揃える |
| 他ルート展開状態の保持 | `docs/NAV.md:15` / `docs/UI.md:52` | 「前ルートの展開を消去」（実装・`NAV.md`）と「内部の開閉状態は残す」（`UI.md`）を揃える |
| 対応画像形式 | `docs/SPEC.md:28` / `crates/pixhive-infrastructure/src/imaging/mod.rs:38-46` | TIFF・ICO・RAW プレビュー・`jpe`・`jfif` の扱いを仕様に反映（または範囲を整理） |
| EXIF サムネイルの方針 | `docs/LOADING.md:13` / `crates/pixhive-infrastructure/src/imaging/exif_thumb.rs` | 「元画像から生成」の記載と、埋め込みサムネイル利用の実装を揃える |
| `theme.cfg` の記載 | `docs/SPEC.md` / `src/main.rs:24-26` | 起動時の配色設定 `viewer-data/theme.cfg` を仕様へ追記（`UI.md` の記載と整合） |
| エラー文言の責務・表記揺れ | `docs/GLOSSARY.md:85` / `crates/pixhive-application/src/error.rs:22-50` | 文言生成場所の記載一致、`NoImages` の句点漏れ、「エクスプローラー」→「エクスプローラ」の統一 |
| 古いファイルパス参照 | `docs/ARCHITECTURE.md:74` | `viewing/visit.rs` → `viewing/visit/mod.rs` |
| 完了済み計画書の整理 | `docs/plans/README.md` | GUI 目視確認待ちで止まっている「実装中」6件の状態を確認し、完了分を仕様へ移して削除 |

---

## 2. バグ・安全性

### 2.1 Application / Domain

- [x] **空・失敗する書籍で `Effect::ReadFrames` が無限ループ**（`crates/pixhive-application/src/viewing/visit/mod.rs:253-286, 350-366`）: 0フレームまたはエラー時に `metadata_pending` が落ちて `frames == 0` のまま再要求される。
- [x] **再生終了したメディアの位置が削除直後に再記録される**（`crates/pixhive-application/src/viewing/media.rs:196-199, 238-243`）: `Accepted::Ended` で `remove_position` した直後に `step_media()` が `record_position` を呼ぶ。
- [x] **`Drop for ViewerService` にパニック時の保存停止ガードが無い**（`crates/pixhive-application/src/viewing/service.rs:313-322`）: パニック時の保存停止は Infrastructure 側（`FileSettingsStore`）で保証し、`recent`/`media_positions` のみある場合も保存対象に含めた。
- [x] **`OpenInExplorer` が別起点・ホームで誤った `scope` を渡す**（`crates/pixhive-application/src/viewing/update.rs:168-173`）: `tab.root` ではなく `Shelf::root_for` で解決した起点を渡す。
- [x] **`open_bookmark` / `open_nav` が visit 成功前に `tab.root`・`from_home` を書き換える**（`crates/pixhive-application/src/viewing/service.rs:230-247`）: 失敗時にホーム画面のまま `tab.root` だけ残る。
- [x] **F5 更新（`RefreshFolder`）の見開き不整合と `epoch` 未検査**（`crates/pixhive-application/src/viewing/visit/mod.rs:233-252, 303-330`）: `retarget` 前に `epoch` を確認し、画像表示中は見開きの `units`/`metadata`/`metadata_pending` をリセットする。
- [x] **`suspend()` で再生位置が保存されず、`restore_image()` が `Media` を復元しない**（`crates/pixhive-application/src/viewing/visit/mod.rs:121-131`, `tabs/mod.rs:125-158, 179-204`）: タブ切り替え・戻る・閉じるで再生位置が失われ、戻る→進むで動画・音声が再開しない。
- [x] **`show_image_folder`（`↑`）の履歴不整合と `Document`/`Media` 未対応**（`crates/pixhive-application/src/viewing/tabs/mod.rs:289-304`, `queries.rs:184-186`）: `suspend()` と `nav.history.clear_image()` を見直し、`Document`/`Media` でも一覧へ戻るよう統一（戻る・進むはメディア前後移動へ変更済み）。
- [x] **背面タブのサブフォルダ取得がアクティブタブ変更で破棄される**（`crates/pixhive-application/src/viewing/tabs/mod.rs:369-382`）: 一時起点（ライブラリ外）で完了前に別タブへ切り替わった場合の採用条件を修正。
- [x] **`SeekMedia` / `SeekMediaBy` の `NaN` 透過と操作ガード漏れ**（`crates/pixhive-application/src/viewing/update.rs:227, 296-316, 323-326`）: `NaN` を弾く、`MoveSelection` に `!viewing` ガード、`MoveTab` に `tab_count()` 検査を追加。
- [x] **`settle()` 内の `mark_opened` 順序**（`crates/pixhive-application/src/viewing/visit/mod.rs:339-348`）: `flush_effects()` より先に `mark_opened` する。
- [x] **`BackgroundEvent::Metadata` の `TabContent::Image` 確認漏れ**（`crates/pixhive-application/src/viewing/visit/mod.rs:287-299`）: `Media` 上での `state_mut()` パニックを防ぐ。
- [x] **`NavExpand` の不変条件抜け**（`crates/pixhive-application/src/settings/nav.rs:26-51, 117-129`）: `from_saved` で非展開ルートの枝を整理、`toggle` で非展開ルート配下の開閉を防ぐ。
- [x] **`TabState::progress` / `preview_target` の0件時エッジケース**（`crates/pixhive-application/src/viewing/tab.rs:122-131, 153-164`）: `images.is_empty()` 時の `(1, 0)` 表示や `frames == 0` 確定時のプレビュー要求を防ぐ。
- [x] **Domain 不変条件**（`crates/pixhive-domain/src/navigation/mod.rs:88-89`, `shelf.rs:69-86`, `viewing/service.rs:179-190`）: `NavigationHistory::commit` の境界保護、`Shelf::align_root` の連動範囲、`ViewerService::root_for` と `Shelf::root_for` の乖離解消。

### 2.2 Infrastructure / Presentation

- [x] **ワーカー panic でデコードキューが永久に詰まる**（`crates/pixhive-infrastructure/src/background/mod.rs:157-168`）: `in_flight` と `prefetching` の解除を `Drop` ガードまたは `catch_unwind` で保証する。
- [x] **`unsafe` / COM 寿命と NULL チェック漏れ**
  - `crates/pixhive-infrastructure/src/playback/engine.rs:15-41`: `CoInitializeEx` の戻り値（`RPC_E_CHANGED_MODE` 等）と `MFStartup` 失敗時の `CoUninitialize()` を正確にペアリングする。
  - `crates/pixhive-infrastructure/src/playback/mf.rs:58-66`: `ptr.is_null()` 検査と panic 時の `Unlock()` ガードを追加する。
  - `crates/pixhive-infrastructure/src/playback/audio.rs:125-140`: `ptr.is_null()` 検査と panic 時の `ReleaseBuffer()` ガードを追加する。
- [x] **画像・PDF・動画の境界チェックと異常値ガード**
  - `crates/pixhive-infrastructure/src/imaging/raster.rs:116-202, 219, 259-308, 353`: 行単位縮小 PNG / BMP に `MAX_SIDE`（32,768px）検査を追加し、`RowBinner::push_row` の `u32` オーバーフローを防ぐ。
  - `crates/pixhive-infrastructure/src/playback/reader.rs:60-80`: `pack_frame` の寸法・stride 検査。
  - `crates/pixhive-infrastructure/src/document/pdf.rs:14-17, 38-39, 59, 115-141`: `fs::read` 上限、`straight_alpha` の `.min(255)` クランプ、NaN/inf 寸法ガード、乗算オーバーフロー対策。
  - `crates/pixhive-infrastructure/src/playback/mf.rs:69-81`: 負の `VT_I8` を `u64` に折り返さない。
  - `crates/pixhive-infrastructure/src/playback/state.rs:134-138`: 再生時間 `0.0` の動画で停止固着しないようにする。
  - `crates/pixhive-infrastructure/src/playback/reader.rs:490-516`: `ERROR` フラグと `ENDOFSTREAM` 同時返却時の最終サンプルを扱う。
  - `crates/pixhive-infrastructure/src/imaging/mod.rs:165-209, 218, 242-246`: アニメーション GIF の先頭フレーム複製をメモリ上限計上に含め、2フレーム目以降の破損時は静止画フォールバック。`decode_bytes` の PNG EXIF 向き反映、`bytes_metadata` の orientation 失敗時のフォールバック。
  - `crates/pixhive-infrastructure/src/imaging/exif_thumb.rs:133-134, 151`: TIFF `field_type` チェックと `MAX_ALLOC` 制限。
  - `crates/pixhive-infrastructure/src/document/epub.rs:57, 116, 124-125, 142, 184-201`: `encryption.xml` の大文字小文字非区別、SVG `xlink:href`、`read_zip` の展開前サイズ上限、`join_zip` の先頭 `/` 対応。
  - `crates/pixhive-infrastructure/src/imaging/raw_preview.rs:28-32, 51-53, 89-95, 121-126`: 本番経路での向き反映、`metadata()` の読み込み上限。
  - `crates/pixhive-infrastructure/src/imaging/raster.rs:97-104, 192-194`: 32bit BMP alpha の意図明示、`orient` 失敗時に空バッファ＋非0寸法を返さない。
  - `crates/pixhive-infrastructure/src/filesystem/mod.rs:123`: `read_dir` エラーの先頭1件を `contents.error` に保持。
  - `crates/pixhive-infrastructure/src/playback/audio.rs:26, 102`: `channels * 2` オーバーフロー防止、`GetCurrentPadding` エラーを drain 扱いしない。
- [x] **共有 `scope` による別タブ画像検証の競合**（`crates/pixhive-infrastructure/src/background/mod.rs`, `runtime.rs`, `ports/mod.rs`）: `ScanFolder` / `ScanCover` / `ScanTree` / `ReadFrames` / `OpenInExplorer` が各自 `scope` 引数を受け取るよう分離し、共有 `WorkerBackend::scope` は `Effect::Activate` でのみ更新するようにして競合を解消。
- [x] **設定・ウィンドウ状態保存の堅牢化**（`crates/pixhive-infrastructure/src/persistence/mod.rs:111-120, 127`, `window_state.rs:61`）: デバウンスの上限時間導入（1000ms）、`window.ron` の一時ファイル＋置換によるアトミック書き込み。
- [x] **`ImageCache::cost` / 比率計算のガード**（`crates/pixhive-presentation/src/image_cache/mod.rs:148, 160`）: `as_bytes(0).unwrap()` と `s.height.0` のゼロ除算をガードする。
- [x] **サブメニュー・メニュー表示領域の不具合**
  - `crates/pixhive-presentation/src/menus/parts.rs:9-14, 53-66`: 兄弟項目ホバー時にサブメニューを閉じる。
  - `crates/pixhive-presentation/src/menus/mod.rs:27`, `menus/target.rs:25-40`: 右端クランプ幅と `RECENT_MENU` の不一致解消、`折りたたむ` 行・サブメニュー高さの見積もり反映。
- [x] **ショートカットの修飾キー判定漏れ**（`crates/pixhive-presentation/src/keymap/mod.rs:144, 197`）: `Ctrl+W` / `Ctrl+Tab` / `Ctrl+O` を `mods.control_only()` 等に絞る。

---

## 3. UI / デザイン・操作性

- [x] **選択・ホバー・エラー表示の修正**
- [x] **タブプレビューとタイトルバーの調整**
- [x] **極狭幅・日本語幅・ヒット判定の修正**
- [x] **角丸・ホバー背景・コントラスト・メニュー整列の統一**
- [x] **ツールチップ・非活性表示・トークン化の整理**（`FONT_UI` / `FONT_ICON`、`ui::tip_view`、`nav_tree/chrome.rs` 非活性表示・折り畳みアイコン、`breadcrumb.rs`、`nav_tree/mod.rs`、`volume.rs`、`RADIUS_CARD` 削除）

---

## 4. アーキテクチャ・パフォーマンス

### 4.1 パフォーマンス

- [x] **一覧スクロール時の `ImageCache` オーバースキャン／LRU**（`crates/pixhive-presentation/src/browser/mod.rs`）: 前後 1 行を保持するオーバースキャンを追加済み（`f083310`）。
- [x] **ホーム画面での `ImageCache` 解放**（`crates/pixhive-presentation/src/home/mod.rs`）: `image_cache.prepare` 経由に変更済み（`774c62d`）。
- [x] **書籍（ZIP/CBZ/EPUB/PDF）の索引・再パース改善**
  - [x] **`crates/pixhive-infrastructure/src/document/mod.rs`**: `insert_cached_index` で `EpubIndex` キャッシュ上限（64件）を導入（`c321dd5` / `f083310`）。
  - [x] `crates/pixhive-infrastructure/src/document/archive.rs`, `epub.rs`: 64KB先行ヘッダー読み（`header_from_reader`）と `thread_local!` ZIP キャッシュ（`with_zip`）を導入（`b23b363`）。
  - [x] `crates/pixhive-infrastructure/src/document/pdf.rs`: `Arc<Pdf>` キャッシュでフレームごとの再読み込み・再パースを回避（`b23b363`）。
- [x] **再生スレッドの A/V ドリフト・シーク残留・125Hz 更新**
  - [x] `crates/pixhive-infrastructure/src/playback/audio.rs`: 停止時の `IAudioClient::Reset()`（`f083310`）。
  - [x] `crates/pixhive-infrastructure/src/playback/mod.rs`: 変化なし時の 8ms `publish()` + `wake()` 抑制（`f083310`）。
  - [x] WASAPI `IAudioClock` 基準 A/V 同期、`Open`/`Stop` の合体（`coalesce_command`）、遅延フレームの不要な `pack_frame` 削減（`b23b363`）。
- [x] **その他の局所ボトルネック**
  - [x] `crates/pixhive-infrastructure/src/playback/audio.rs`: `as_slices` + `copy_from_slice` + `drain` による塊コピー化済み。
  - [x] `crates/pixhive-infrastructure/src/imaging/raster.rs`: `downscale_bmp` を `BufReader` 化（`f083310`）。
  - [x] `crates/pixhive-infrastructure/src/filesystem/mod.rs`: `first_image_or_child` で `entry.file_type()` 先行判定により非画像 stat を削減（`b23b363`）。
  - [x] `crates/pixhive-infrastructure/src/imaging/mod.rs`: JPEG 読み込み前に `MAX_ALLOC` 検査（`f083310`）。
  - [x] `crates/pixhive-infrastructure/src/background/workers.rs`: `images.len() <= 1` ではスレッドを無駄に立てない。
  - [x] `crates/pixhive-presentation/src/image_pane/mod.rs`, `seek_bar/mod.rs`: 登録済みアニメーションの毎フレームクローン回避、`attach_unit_preview` の `seek_preview_requests` 共通化（`b23b363`）。
  - [x] `crates/pixhive-presentation/src/volume.rs`, `title_bar.rs`: `reveal_volume` の二重 `notify()` 削減、ループ外の `Instant::now()` 共有（`b23b363`）。
  - [x] `crates/pixhive-infrastructure/src/background/mod.rs`: 完了済みハンドル刈り取りと `drop` 時の `join()` 追加（OS モーダル `pick_folder` は除外）（`b23b363`）。
  - [x] `crates/pixhive-infrastructure/src/persistence/dto.rs`: `From<SettingsDto>` 内の `canonical_roots`（同期 FS 呼び出し）を `persistence/mod.rs` のロード処理へ移動（`b23b363`）。

### 4.2 責務・境界・重複整理

- [x] **`render()` 内の副作用整理**（`browser/mod.rs`, `home/mod.rs`, `nav_tree/model.rs`）: 描画駆動モデルで可視範囲確定後に要求発行する境界を保ちつつ、レイアウト・イベント・アニメーション同期をヘルパー関数へ分離（`71adce6`）。
- [x] **`tests/architecture.rs` を workspace 構成に合わせる**（`774c62d`）
- [x] **肥大関数・`too_many_lines` 抑制の解消**
  - [x] `crates/pixhive-application/src/viewing/update.rs`（`execute_command` 分割、`f0071c6`）
  - [x] `browser/mod.rs`、`home/mod.rs`、`image_pane/mod.rs`、`tab_strip/mod.rs` の `#[expect(clippy::too_many_lines)]` を撤去（`71adce6`）。（テストデータ表 `keymap/tests.rs` の抑制は維持）
- [x] **重複ヘルパー・キャッシュの集約**
  - [x] ファイル名抽出（`ui::file_name_label`）を共通化（`71adce6`）
  - [x] document / media タイル描画と `tile_shell` 上書きを `card_tile` / `icon_tile` に統合（`71adce6`）
  - [x] 6つのコンテキストメニュー構築を `cmd_item` / `explorer_item` / `bookmark_toggle_item` に共通化（`71adce6`）
  - [x] `document::header` → `imaging::bytes_metadata`、`document::cached_frames`、`imaging::decode_jpeg_file`、`playback/cover.rs` の `AUDIO_EXT` / `PixelOrder::Bgra` を共通化（`71adce6`）
  - [x] `viewing/tabs/mod.rs`（`open_beside_tab`）、`service.rs` / `tabs/mod.rs`（`reset_to_home`、`f0071c6`）、`update.rs`（`seek_media_to` / `recompute_units`、`f0071c6`）を共通化
  - [x] `BrowserState::reset()` に `covers.clear()` と `pending_covers.clear()` を追加、`request_cover` と `ScanFolder` の `pending` 共有を `pending_covers` に分離（`71adce6`）
- [x] **型安全性の強化**
  - [x] `home/mod.rs`: `index + 10_000` のマジックオフセットを型付き ID タプルへ（`b3ec491`）。
  - [x] `background_tabs.rs`: `OpenId` の `u64::MAX - seq` が `VisitId` との衝突回避であることをコメント明示（`71adce6`）。
  - [x] `media.rs`: `(u64, PathBuf)` → `(Generation, PathBuf)`、`preview.rs`: 型付き構造体／enum へ（`b3ec491`）。
  - [x] `queries.rs`, `view_model.rs`, `nav_tree/mod.rs`, `sidebar/mod.rs`: `&PathBuf` → `&Path` および不要な `to_path_buf()` 除去（`71adce6`）。
  - [x] `playback/state.rs`: `AudioFailed` / `SeekFailed` 等を個別の `ViewerError` へマッピング（`b3ec491`）。
  - [x] `ids.rs`: 5つの newtype のボイラープレートをマクロ整理（`b3ec491`）。

---

## 5. 残り（テスト・検証・CI・小整理）

- [x] **§2 のバグに対する回帰テスト追加**（`774c62d` / `b05371e`）
  - `ReadFrames` の 0件 / `Err` 後の `poll()` 繰り返し
  - `Accepted::Ended` 後に `ended_path` が `media_positions` に残らないこと
  - ホームタブでの `OpenInExplorer` の `scope`
  - 画像表示中（見開き）の `RefreshFolder` と `epoch` 不一致 `BackgroundEvent::Folder`
  - `open_bookmark` 失敗時の `tab.root` 維持、一時起点の背面タブ完了
  - `SeekMedia(f64::NAN)` / `SeekMediaBy(f64::NAN)`、`NavExpand::from_saved` の不要枝削除
  - 既存テスト名 `media_opens_in_the_same_tab_and_autoplays` への改名
  - `media_back_and_forward_step_between_neighbor_media`（`a12fbf3`）
- [x] **`verify.ps1` の `--release` 二重ビルド見直し**（`b05371e`）: `architecture` にも `$profileArgs` を適用。
- [x] **デッドコード・小さな残骸の削除**（`774c62d` / `2a0265e` / `b05371e` / `c321dd5`）: `text.rs` / `NewHomeTab` / `append_active` / `_root` / 二重 `save()` / `state_mut()` 読み取り専用箇所 / `in_order` 4バイト境界 assert / リプレイ時 seek エラー処理 / `crash.log` パニックフック / `FileSettingsStore` 共有化。
