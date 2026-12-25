# パフォーマンス・メモリ改善計画（Part 2: 残り全 28 項目）

- 作成日: 2026-12-26
- 起点: `origin/main`（`9ee0e08`, PR #77 マージ済み）
- 方針: 前回の残課題 28 項目をすべて完了し、劣化のないことを確認した上で本計画書を削除する。

## Application / Domain（14 件）

- [ ] **C-4 [高] `Effect::ReadMetadata` の `ImageList` 全件ディープクローン解消**
- [ ] **C-5 [高] `save_settings()` の `AppSettings` 全体フルクローン削減（Infra 側含む）**
- [ ] **C-6 [中] `BrowserState::contents` / `covers` の上限なし肥大化と `hand_over` 全件移送**
- [ ] **C-7 [中] `ClosedTab` の `BrowserState` / `metadata` / `units` 丸ごと保持**
- [ ] **C-10 [中] `FolderContents::index_of()` の毎回全件線形スキャン**
- [ ] **C-11 [中] `tree_folders()` の毎回 `Vec<PathBuf>` クローン解消**
- [ ] **C-13 [中] `preview_target()` の比較前 `PathBuf` クローン解消**
- [ ] **C-16 [低] `local_step()` + `restore_image()` の二重線形探索解消**
- [ ] **C-19 [低] `execute_shelf_or_tab_command` を所有値で受け取り `PathBuf` move**
- [ ] **C-20 [低] `cover_image()` / `tab_label()` / `error()` の毎度所有型確保解消**
- [ ] **C-22 [塵積] `TabState` の `remember` + `record_image` 二重 clone と `nav.arrived` 借用化**
- [ ] **C-24 [塵積] `media_neighbor()` の選択位置キャッシュ**
- [ ] **C-29 [塵積] `push_closed()` の `Vec::remove(0)` を `VecDeque` 化**
- [ ] **C-31 [塵積] `snapshot_active()` の重複ルックアップ整理**

## Infrastructure（6 件）

- [ ] **D-2 [中] BMP 下から上スキャンの `BufReader::seek` スラッシング・二重行バッファ解消**
- [ ] **D-5 [中] `cover_pool` の `Mutex<mpsc::Receiver>` を `async_channel` 化し古い `epoch` をスキップ**
- [ ] **D-6 [中] `WorkerBackend` のジョブ毎 `thread::spawn` を常駐軽量プール化**
- [ ] **D-20 [塵積] `WorkerBackend` の `scope` を `Arc<Path>` 化**
- [ ] **D-22 [塵積] `playback` の `cover::extract_cover` 二重 `metadata` 解消・`native_subtype` 遅延評価・`configure_audio` 逐次生成・`Volume` の不要 `snapshot.clone()`**
- [ ] **D-25 [塵積] `background/timings.rs` の取りこぼし掃除と `FAVUM_PERF=1` 時キー軽量化**

## Presentation（8 件）

- [ ] **D-29 [低] `seek_bar/preview.rs` の要求再構築・再 `resolve()`・3 `Vec` スタック配列化**
- [ ] **D-30 [低] `handle_key_down` の毎キー `current_folder.cloned()` 解消**
- [ ] **D-32 [低] `command()` の no-op 時 `cx.notify()` / 不要な `title_bar` 更新削減**
- [ ] **D-33 [低] `menus/` の毎フレーム `target.clone()` / `recent` クローン / `wrapped_path` キャッシュ**
- [ ] **D-34 [低] `breadcrumb_segments` の `(root, current)` キャッシュ**
- [ ] **D-35 [低] `file_name_parts` / `full_path`（遅延化） / `display_name` / `media_time_label` の毎フレーム文字列確保削減**
- [ ] **D-37 [塵積] `image_pane/mod.rs` の `groups.insert(0, ...)` と空アニメ分岐、`sticky_nav_items` の一時 `Vec` 削減**
- [ ] **D-38 [塵積] `render()` の `poll_and_sync()` を必要契機へ絞る検討**
