# 全体リファクタリング設計書

- 作成日: 2026-12-25
- ステータス: 実装中（一部フェーズ完了・PR 積み上げ中）
- 対象: `favum-domain` / `favum-application` / `favum-infrastructure` / `favum-presentation` / `src/main.rs`
- 目的: 設計・責務・拡張性・保守性・依存関係の観点で現行コードベースを棚卸しし、対応者が判断に迷わず 1 タスク＝1 PR で段階的に実施できる具体的なリファクタリング計画を残す。

> 本設計書は調査時点のコードベースに対する提案であり、実装・ブランチ作成は未実施。
> 実施時は各タスク単位で「挙動変更ゼロ」を原則とし、`./verify.ps1 -Fast`（リリース前相当の変更を含む場合は `./verify.ps1 -Scope All`）を通す。

---

## 1. 全体評価

### 維持すべき強み
- **Clean Architecture の依存方向**: `favum-domain` の依存クレートは空で極めて健全。`crates/favum-domain/tests/architecture.rs` による機械検査も機能している。
- **lint 規律**: 全クレートで `#[allow(...)]` は **0 件**、`unsafe_op_in_unsafe_fn = "deny"`、`undocumented_unsafe_blocks = "warn"` が有効。`unsafe` 箇所にはすべて `// SAFETY:` コメントが付与されている。
- **ベンチ・診断コードの分離**: `infrastructure/bench.rs` および `application/viewing/harness.rs`・`bench.rs` は `#[cfg(test)]` 配下にあり本番バイナリへ混入しない。`perf.rs` も `OnceLock<bool>` で通常時のオーバーヘッドは最小。

### 優先的に解消すべき課題
| 分類 | 件数・規模 | 主な該当箇所 |
|---|---|---|
| **ルール違反（`impl` 分散）** | `ViewerService`: 8 ファイル / `Viewer`: 10 ファイル | `.agents/rules/rust.md` 上限は 3 ファイル |
| **ルール違反（Entity 直接書換）** | 子 Entity 6 個中 5 個（`sidebar` のみ遵守） | `title_bar`, `browser`, `home`, `image_pane`, `seek`, `volume` |
| **ルール違反（120 行超描画関数）** | 4 関数 | `home::render_home` (128), `nav_tree::nav_tree_panel` (125), `volume::attach_controls` (121), `browser::browse` (121) |
| **ルール違反（色直書き / `expect`）** | 色直書き 3 箇所 / `#[expect]` 6 箇所 | `folder_card.rs` のアルファ直書き、`keymap/tests.rs`・`command_reset.rs` 等のテスト長大化 |
| **二重保持（バグ源）** | 3 箇所 | `TreeCache::branches` と `BrowserState::branches`、音量（`volume` と `snapshot.volume`）、`tab_count()` の暗黙規約 |
| **型安全性・境界の漏れ** | `OpenId`/`VisitId` ハック、生 `u64` / `String` エラー | `background_tabs.rs`, `queries.rs`, `view_model.rs`, `imaging/raster.rs`, `document/pdf.rs`, `filesystem`, `exe_icon` |
| **ロジック重複** | 4 箇所 | JPEG デコード経路、`RenderImage` 変換 4 箇所、`fast_image_resize` 呼び出し 2 箇所、`PlaybackError` → `ViewerError` 変換 2 箇所 |
| **未テストの複雑コード** | 1 ファイル | `imaging/raster.rs` (400 行・単体テスト 0 件) |
| **ファイル肥大化** | 本体 400 行超: 10 ファイル / テスト 300 行超: 8 ファイル | `playback/reader.rs` (1293), `viewing/tabs/tests.rs` (1253), `keymap/tests.rs` (843) など |

---

## 2. フェーズ別ロードマップ

依存関係が少なく効果の高い順に実施する。同じフェーズ内の並列実施が可能なタスクもある。

```mermaid
flowchart TD
    P1["Phase 1: 低リスク即効改善 (R-01..R-04)"]
    P2["Phase 2: 型安全性・二重保持の解消 (R-05..R-07)"]
    P3["Phase 3: エラー型統一 (R-08..R-10)"]
    P4["Phase 4: Presentation カプセル化と分割 (R-11..R-14)"]
    P5["Phase 5: Application 集約と Effect 統一 (R-15..R-17)"]
    P6["Phase 6: Infrastructure 分割と重複統合 (R-18..R-21)"]
    P7["Phase 7: 仕上げ整理 (R-22..R-25)"]

    P1 --> P2
    P1 --> P4
    P2 --> P3
    P2 --> P5
    P3 --> P6
    P4 --> P7
    P5 --> P7
    P6 --> P7
```

---

## 3. 詳細設計（タスク別仕様）

各タスクは **1 PR** で完結する単位に切っている。

### Phase 1: 低リスク即効改善（テスト分離・色定数・共通ヘルパー）

#### R-01: Presentation のテスト分割と `#[expect(clippy::too_many_lines)]` 解消
- **対象**:
  - `crates/favum-presentation/src/keymap/tests.rs` (843 行、単一関数 `keymap_table_covers_all_keys_modes_modifiers_and_guards` 780 行)
  - `crates/favum-presentation/src/command_reset.rs` (340 行、テスト関数 `reset_for_matches_command_classification_table` 270 行)
- **具体的な変更**:
  1. `keymap/tests.rs` を `keymap/tests/` ディレクトリへ分割：
     - `keymap/tests/mod.rs`: 共通ビルダー（`base_list`, `base_image`, `base_media`）とモジュール宣言
     - `keymap/tests/navigation.rs`: 一覧・閲覧の移動、Alt+矢印、Backspace
     - `keymap/tests/tabs_and_window.rs`: タブ操作、`F` 全画面、`Esc`、`Ctrl+O`/`Ctrl+D`
     - `keymap/tests/media_and_guards.rs`: メディア操作、修飾キー、`picking` / `menu_open` ガード
  2. `keymap/tests/mod.rs` にある `#[expect(clippy::too_many_lines)]`（旧 L60）を削除する。
  3. `command_reset.rs` のテスト（L70–339）を以下 3 関数に分割し、L66 の `#[expect(clippy::too_many_lines)]` を削除する：
     - `seek_and_volume_reset_table`
     - `tab_hover_reset_table`
     - `navigation_and_settings_reset_table`
  4. （任意）`command_reset::reset_for` 本体を `_` ワイルドカードなしの網羅 `match` へ変更し、将来の `ViewerCommand` 追加時に分類漏れをコンパイルエラーで検知できるようにする。
- **不変条件**: 全テストケースを 1 件も落とさないこと。
- **期待効果**: `favum-presentation` 内の `#[expect(...)]` が 0 件になる。

#### R-02: Application の肥大テスト分離
- **対象**:
  - `crates/favum-application/src/viewing/background_tabs.rs` (573 行: 本体 ~260 / テスト ~310)
  - `crates/favum-application/src/viewing/restore.rs` (393 行: 本体 ~210 / テスト ~185)
  - `crates/favum-application/src/viewing/tabs/tests.rs` (1,253 行、単一関数 663 行)
  - `crates/favum-application/src/viewing/visit/tests.rs` (617 行)
  - `crates/favum-application/src/viewing/tests/mod.rs` (501 行)
- **具体的な変更**:
  1. `background_tabs.rs` → `background_tabs/mod.rs` + `background_tabs/tests.rs` に分離。
  2. `restore.rs` → `restore/mod.rs` + `restore/tests.rs` に分離。
  3. `viewing/tabs/tests.rs` → `viewing/tabs/tests/` ディレクトリ化：
     - `mod.rs`: 共通・履歴・プレビュー
     - `kind_table.rs`: `tab_kind_operation_table_covers_all_five_kinds`（旧 L322–984）
     - `pending_open.rs`: 仮タブ・非同期オープン
     - `lifecycle.rs`: 新規ホーム・閉じる・`RestoreTab`・並べ替え
  4. `viewing/visit/tests.rs` → `viewing/visit/tests/` ディレクトリ化：
     - `mod.rs` / `scan_and_cache.rs` / `history_nav.rs` / `spread_and_docs.rs` / `media_and_errors.rs`
  5. `viewing/tests/mod.rs` → モジュール宣言のみにし、`images.rs` / `media.rs` / `settings_and_nav.rs` へ分割。
  6. テスト関数分割により `viewing/tabs/tests.rs:318` 等の `#[expect(clippy::too_many_lines)]` を外せる箇所は外す。
- **不変条件**: `viewing/mod.rs` のモジュール構成（`#[path]` 不使用）を維持。
- **注意**: `crates/favum-domain/tests/architecture.rs` の `module_segments` 関数（L255–272）に `background_tabs` / `restore` のパス名判定が含まれているため、ディレクトリ化しても壊れないことを確認する。

#### R-03: `folder_card.rs` の色直書きを `theme.rs` へ移動
- **対象**:
  - `crates/favum-presentation/src/folder_card.rs` L96, L98, L172
  - `crates/favum-presentation/src/theme.rs`
- **現状**:
  - `rgba((theme::bg_active() << 8) | 0xeb)`
  - `rgba((theme::bg_active() << 8) | 0xff)`
  - `rgba((theme::bg_seek_rail() << 8) | 0xdc)`
- **具体的な変更**:
  1. `theme.rs` に以下の名前付き関数または RGBA ヘルパーを追加（`pub(super)`）：
     - `ext_chip_overlay_bg() -> Rgba`（`bg_active` + alpha `0xeb`）
     - `ext_chip_bg() -> Rgba`（`bg_active` + alpha `0xff`）
     - `image_label_overlay_bg() -> Rgba`（`bg_seek_rail` + alpha `0xdc`）
  2. `folder_card.rs` の 3 箇所を上記呼び出しに置換する。
- **期待効果**: `.agents/rules/presentation.md` の「色は `theme.rs` の定数だけを使う」を完全遵守。

#### R-04: `RenderImage` 生成の共通ヘルパー抽出（`image` クレート参照の 1 箇所化）
- **対象**:
  - `crates/favum-presentation/src/ui.rs`（追加先）
  - `crates/favum-presentation/src/lib.rs` L327–328 (`media_image`)
  - `crates/favum-presentation/src/image_cache/mod.rs` L68, L95 (`accept`)
  - `crates/favum-presentation/src/image_pane/mod.rs` L54, L60 (`sync_animations`)
  - `crates/favum-presentation/src/tab_strip/mod.rs` L104, L110 (`sync_tab_preview`)
- **現状**: 4 箇所すべてで `image::RgbaImage::from_raw(w, h, bytes)` → `image::Frame::new(buf)` → `Arc::new(gpui::RenderImage::new(vec![frame]))` が重複。
- **具体的な変更**:
  1. `ui.rs` に追加：
     ```rust
     pub(super) fn render_image(width: u32, height: u32, rgba: Vec<u8>) -> Option<Arc<gpui::RenderImage>>
     ```
     （`width == 0 || height == 0` などの不正寸法チェックもここに統一）
  2. 上記 4 箇所を `ui::render_image(...)` 呼び出しに置換する。
- **補足**: `gpui::RenderImage::new` が `image::Frame` を要求するため、`favum-presentation/Cargo.toml` から `image` 依存自体は削除できない。本タスクで直接参照箇所を `ui.rs` の 1 箇所に閉じ込める。

---

### Phase 2: 型安全性と二重保持の解消（Application）

#### R-05: ツリー分岐キャッシュの二重保持解消（`TreeCache` 一本化）
- **対象**:
  - `crates/favum-application/src/viewing/tree.rs` (`TreeCache::branches`)
  - `crates/favum-application/src/browsing/mod.rs` L116 (`BrowserState::branches`), L145–165 (`hand_over`)
  - `crates/favum-application/src/viewing/visit/mod.rs` L256–265 (`BackgroundEvent::Tree` 受信時)
  - `crates/favum-application/src/viewing/queries.rs` L159–174 (`tree_folders`)
- **現状**: `BackgroundEvent::Tree` 受信時に同じ `(path, folders)` を `TreeCache::branches` と `BrowserState::branches` の両方へ clone 挿入しており、`tree_folders()` が `contents` → `tree.branches` → `tab.browser.branches` の 3 段フォールバックになっている。
- **具体的な変更**:
  1. ツリー分岐キャッシュの正本を `TreeCache` に一本化する。
  2. `BrowserState::branches` フィールドおよび `hand_over` 内の `branches` 転送処理を削除する。
  3. `viewing/visit/mod.rs` は `tree.branches` のみに挿入する。
  4. `queries.rs::tree_folders()` は `contents` → `tree.branches` の 2 段参照にする。
- **不変条件**: 起点変更時・世代不一致時の stale 破棄は `TreeCache` 側の `epoch` 照合で維持する。
- **期待効果**: 余計な `Vec<PathBuf>` クローンとタブ切替時の不整合リスクを除去。

#### R-06: 音量の二重保持解消
- **対象**:
  - `crates/favum-application/src/viewing/media.rs` L16 (`MediaState::volume`)
  - `crates/favum-application/src/ports/mod.rs` L28 (`MediaSnapshot::volume`)
- **具体的な変更**:
  - 音量の正本を `MediaState::snapshot.volume` または `MediaState::volume` のどちらか一方に一本化する。
  - **推奨**: UI / 保存向けは `MediaState::volume()` メソッドから `snapshot.volume` を返すようにし、重複フィールド `MediaState::volume` を削除する（`MediaSnapshot` はバックエンドからの確定値スナップショットなので、`set_volume` 時だけコマンド送信＋必要なら楽観更新で `snapshot.volume` を書き換える）。
- **不変条件**: 音量変更直後の再描画で古い音量へちらつかないこと（必要なら既存テストで確認）。

#### R-07: `OpenId`/`VisitId` ハックの廃止と newtype / `ViewerError` 漏出の是正
- **対象**:
  - `crates/favum-application/src/viewing/background_tabs.rs` L241–242 (`OpenId::new(u64::MAX - self.sequence.get())`)
  - `crates/favum-application/src/viewing/tabs/open.rs` L64 (`VisitId::new(id.get())`)
  - `crates/favum-application/src/viewing/visit/mod.rs` L247 (`OpenId::new(id.get())`)
  - `crates/favum-application/src/ports/mod.rs` (`BackgroundEvent`)
  - `crates/favum-application/src/viewing/queries.rs` L94 (`error`), L97 (`generation`)
  - `crates/favum-application/src/view_model.rs` L28 (`generation`), L176 (`error`)
  - `crates/favum-application/src/viewing/tabs/mod.rs` L42 (`update_tab_preview`)
  - `crates/favum-application/src/browsing/mod.rs` L16 (`FolderContents::error`)
- **具体的な変更**:
  1. `OpenId` / `VisitId` 衝突回避ハックの撤去：
     - `BackgroundPort` / `BackgroundEvent` に `BackgroundEvent::TabOpened { id: OpenId, result: Result<Visit, ViewerError> }` を追加するか、`VisitTarget { Foreground(VisitId), Background(OpenId) }` を導入する。
     - `u64::MAX - self.sequence.get()` と `VisitId::new(id.get())` / `OpenId::new(id.get())` の相互変換を全廃する。
     - `Tabs` の `OpenId` は単純な単調増加カウンタ（`1, 2, 3...`）にする。
  2. 生の `u64` 漏出を newtype へ戻す：
     - `queries.rs:97` / `view_model.rs:28`: `generation(&self) -> Generation`（`u64` 化は Presentation の表示・キャッシュキー境界のみで行う）
     - `tabs/mod.rs:42`: `update_tab_preview(&mut self, ...) -> Option<PreviewId>`
     - ※ `MediaSnapshot::frame_id: u64` はコメントで意図が明記されているため維持。
  3. 生の `String` エラー漏出を `ViewerError` へ変更：
     - `FolderContents::error: Option<ViewerError>`
     - `queries.rs:94` / `view_model.rs:176`: `error(&self) -> Option<&ViewerError>`
     - 表示文字列への変換（`Display` / メッセージ関数）は Presentation 側で行う。
- **注意**: `favum-infrastructure/src/background/` および `favum-presentation/` の呼び出し箇所も同 PR で追従する。

---

### Phase 3: エラー型の統一（Infrastructure）

#### R-08: `imaging` / `document/pdf.rs` の `String` エラー撤去
- **対象**:
  - `crates/favum-infrastructure/src/imaging/mod.rs` (`ImagingError`, L155, L336 の `Box<dyn Error>`)
  - `crates/favum-infrastructure/src/imaging/raster.rs` (全関数が `Result<_, String>`)
  - `crates/favum-infrastructure/src/document/pdf.rs` (`decode_frame` が `Result<_, String>`)
  - `crates/favum-infrastructure/src/document/mod.rs` L198 (`.map_err(DocumentError::Pdf)`)
- **具体的な変更**:
  1. `imaging::ImagingError` に `raster.rs` が必要とするバリアント（例: `InvalidDimensions`, `AllocationLimit`, `ResizeFailed`, `Io(std::io::Error)` 等）を定義する。
  2. `imaging/raster.rs` の全公開・内部関数の戻り値を `Result<_, ImagingError>` に変更する。
  3. `imaging/mod.rs` の `Box<dyn std::error::Error>` 経由の文字列化を削除し、`From` 実装または直接バリアント変換へ統一する。
  4. `document/pdf.rs::decode_frame` の戻り値を `Result<DecodedImage, DocumentError>` へ変更する。
- **前提**: R-08 の前に **R-19（`imaging/raster.rs` への単体テスト追加）** を先に入れておくとより安全。

#### R-09: `filesystem` / `exe_icon` の `FsError` enum 化
- **対象**:
  - `crates/favum-infrastructure/src/filesystem/mod.rs`
  - `crates/favum-infrastructure/src/exe_icon.rs`
- **現状**: すべて日本語固定文言の `String` を返している。
- **具体的な変更**:
  1. `filesystem` に `FsError` enum（`InvalidScope`, `ExplorerUnavailable`, `ExecutableUnavailable`, `Io(std::io::Error)` 等）を定義する。
  2. 日本語文言は `impl std::fmt::Display for FsError` に集約し、既存テスト `filesystem_error_messages_match_current_japanese_text` の文言を完全維持する。
  3. `exe_icon` にも小さな `ExeIconError` enum を導入するか、既存の `ImagingError` へ変換する。
  4. `background/workers.rs:78` でエラーを `.to_string()` して破棄している箇所を整理し、必要なら構造化ログまたは `ViewerError` の原因種別へ接続できるようにする。

#### R-10: `PlaybackError` → `ViewerError` 変換の一本化
- **対象**:
  - `crates/favum-infrastructure/src/playback/mod.rs` (`into_open_error`)
  - `crates/favum-infrastructure/src/playback/state.rs` L58–67
- **具体的な変更**:
  - `playback/state.rs` 内の重複マッピングを削除し、`playback/mod.rs` の変換メソッド（または `From<PlaybackError> for ViewerError`）1 箇所に統一する。

---

### Phase 4: Presentation の子 Entity カプセル化と長大描画関数の分割

> `.agents/rules/presentation.md` の「子 Entity のフィールドを `Viewer` から書き換えない」「組み立てが 120 行を超えたら部分要素ごとの関数に分ける」に適合させる。

#### R-11: 子 Entity フィールドの private 化とメソッド追加
各 Entity ごとにフィールドを非公開にし、外部（`Viewer` の各描画・イベント関数）からの直接代入をすべてメソッド呼び出しへ置換する。

| Entity | ファイル | 現状の直接書換箇所 | 追加するメソッド例 |
|---|---|---|---|
| `TitleBar` | `title_bar.rs` | `lib.rs` L260–286、`title_bar.rs` L171–183, L333–355、`tab_strip/mod.rs` L51–67, L85–111, L299–327, L363–373, L442–445 | `begin_tab_drag`, `update_tab_drag`, `finish_tab_drag`, `begin_tab_hover`, `end_tab_hover`, `clear_hover_if_blocked`, `sync_preview_id`, `replace_preview_image`, `on_tab_moved`, `on_tab_closed`, `clear_highlight_if_seq` |
| `Browser` | `browser/state.rs` | `browser/mod.rs` L114–123, L185, L200–217, L270–277, L434–447 | `sync_generation(gen, offset, reveal)`, `begin_scroll() -> u64`, `settle_scroll(token) -> bool`, `prepare_visible(...) -> (Range<usize>, f32)`, `set_hovered(index, over) -> bool` |
| `HomeState` | `home/state.rs` | `home/mod.rs` L308–327 | `update_layout(...)` |
| `ImagePane` | `image_pane/state.rs` | `image_pane/mod.rs` L19–94 | `sync_animations(...)`, `set_anim_timer(...)`, `clear_anim_timer()` |
| `SeekBar` | `seek_bar/mod.rs` | `seek_bar/mod.rs` L110–137, L162–169, L180–185, L204–208 | `track_pointer`, `begin_drag`, `finish_drag`, `cancel_drag` |
| `VolumePopup` | `volume.rs` | `volume.rs` L54–75, L114–142, L160 | `reveal`, `clear_if_token`, `begin_drag`, `update_hover` |

- **補足（`forward` 購読の整理）**: `lib.rs` L94–105 で 6 つの子 Entity すべてに `forward(&entity, cx)` を設定しているが、現在どこからも `cx.emit(ViewerCommand)` されていない。今後 emit する予定がなければ `forward` 購読を整理する（または「将来 emit する」方針を明記）。
- **推奨分割**: 1 PR で全 Entity を触ると差分が大きいため、`TitleBar`+`tab_strip` / `Browser` / `ImagePane` / `SeekBar`+`VolumePopup`+`HomeState` の 3〜4 PR に分ける。

#### R-12: 120 行超の描画関数（4 箇所）の分割と関連ファイル分離
1. **`home/mod.rs` (362 行)**
   - `render_home` (L234–361, 128 行) から空状態表示・セクション配置・スクロール枠組み立てをプライベート関数へ抽出。
   - `home_card` (L114–194, 81 行) の内部も必要に応じ整理。
2. **`nav_tree/mod.rs` (329 行)**
   - `nav_tree_panel` (L199–323, 125 行) から `sync_tree_scroll`, `build_sticky_overlay`, `resize_divider` を抽出。
   - `tree_row` (L61–158, 98 行) もラベル/アイコン部分を小関数化。
3. **`volume.rs` (362 行)**
   - `attach_controls` (L185–305, 121 行) を `control_buttons`, `time_label`, `volume_popup_slider` に分割。
4. **`browser/mod.rs` (611 行)**
   - 新ファイル `browser/tile.rs`（`pub(super)`）へ `TileItem`, `tile_shell`, `card_tile`, `icon_tile`, `tile_with_events`, `folder_tile`, `image_tile`, `executable_tile`, `thumbnail_tile` を移動。
   - `browse` (L227–347, 121 行) から `sync_and_drop_images`（`image_cache.prepare` + `perf` drop 計装）を抽出して 80 行以下にする。
   - **不変条件**: `image_cache.prepare` の呼び出し順と `window.drop_image` のタイミングを変えないこと。

#### R-13: `image_pane/mod.rs`・`tab_strip/mod.rs`・`lib.rs` の責務整理
1. **`image_pane/mod.rs` (430 行)**
   - `attach_media` (L323–429, 107 行) と `lib.rs` の `media_image` (L310–334) およびメディアエラーカードを新ファイル `image_pane/media.rs` へ移動。
   - `prepare_view_images` (L112–228, 117 行) 内の `request_at` と `ratios` 計算を `pub(super)` ヘルパーへ抽出。
2. **`tab_strip/mod.rs` (535 行)**
   - `tab_tip_card` / `render_tab_tip_card` / `sync_tab_preview` を新ファイル `tab_strip/preview.rs` へ分離。
   - `tab_button` (L380–498, 119 行) 内のイベント登録を `bind_tab_events` へ抽出し、「計算 → 組み立て → イベント登録」の順を明確化。
3. **`lib.rs` (486 行)**
   - `Viewer::command` (L196–309, 114 行) を以下の 3 段に分解：
     - `record_direction_and_perf`（事前フック）
     - リセット適用 + `service.execute`
     - `sync_tabs_after_command`（事後タブ同期）

#### R-14: `menus/mod.rs` (560 行) の分割と高さ計算の自動化
- **対象**: `menus/mod.rs`, `menus/parts.rs`, `menus/target.rs`
- **現状**: `reserve_height()`（`target.rs` L28–44）にマジックナンバーの高さ（`148.`, `156.`, `80.`, `108.`, `180.`, `140.`, `84.`, `48.`）が手書きされており、メニュー項目追加時に 2–3 ファイル同期が必要。
- **具体的な変更**:
  1. `menus/target_menus.rs` へ `target_menu`, `cmd_item`, `explorer_item`, `bookmark_toggle_item`, `tab_menu`, `library_menu`, `bookmark_menu`, `tree_folder_menu`, `list_folder_menu`, `list_executable_menu`, `list_file_menu` を移動。
  2. `menus/submenus.rs` へ `recent_submenu`, `display_mode_submenu`, `DisplayModeMenuProps`, `check_row`, `shortcut_hint` を移動。
  3. `menus/parts.rs`（または `layout.rs`）にメニュー寸法定数（`MENU_WIDTH`, `MENU_ROW_HEIGHT`, `MENU_SEPARATOR_HEIGHT`, `DISPLAY_MODE_SUBMENU_WIDTH` 等）を定義する。
  4. `reserve_height()` を「項目数 × `MENU_ROW_HEIGHT` + セパレータ数 × `MENU_SEPARATOR_HEIGHT` + パディング」の純粋計算へ置き換える。
  5. `menus/target.rs` から不要な `gpui::Point` 依存を切り離し、高さ計算を GPUI 非依存で単体テスト可能にする。

---

### Phase 5: Application の `impl` 集約と `Effect::Save` 経路統一

#### R-15: 長大関数（`execute_command` / `restore_next` / `adopt` / `finish_visit`）の分割
- **対象**:
  - `viewing/update.rs:262–379` `execute_command` (**118 行** — `clippy::too_many_lines` 上限 120 行直前)
  - `viewing/restore.rs:99–207` `restore_next` (109 行)
  - `viewing/visit/mod.rs:238–344` `adopt` (107 行)
  - `viewing/visit/mod.rs:59–139` `finish_visit` (81 行)
- **具体的な変更**:
  1. `execute_command` を関心別の private helper へ分割（ナビ / タブ / ブックマーク・ライブラリ / 表示設定 / アイテム操作）。
  2. `restore_next` を `plan_restore`（初回計画構築）と `build_restored_tabs`（タブ復元）に分割。
  3. `viewing/visit/mod.rs` (472 行) を `visit/adopt.rs`（イベント種別ごとの小関数＋`retarget`）と `visit/settle.rs`（`settle` / `ensure_folder` / `ensure_tree`）へ分割し、`visit/mod.rs` を 200 行前後に縮小。

#### R-16: `impl ViewerService` の集約（8 ファイル → 3 ファイル以下）と `Model` 整理
- **現状の `impl ViewerService` 分散（8 ファイル — `.agents/rules/rust.md` 上限 3 ファイル）**:
  1. `viewing/service.rs:72`（＋`Drop` L354）
  2. `viewing/queries.rs:26`
  3. `viewing/update.rs:15`
  4. `viewing/media.rs:192`
  5. `viewing/restore.rs:43`
  6. `viewing/tabs/mod.rs:15`
  7. `viewing/tabs/open.rs:9`
  8. `viewing/visit/mod.rs:13`
- **具体的な変更**:
  1. 状態遷移・検索・集計ロジック（I/O を伴わない純粋操作）を `Model` または各集約（`Tabs`, `MediaState`, `TabState`, `TreeCache`, `LoadingCoordinator`）のメソッドへ降ろす。
     - あわせて `Model::posted`（`model.rs:28`）を `LoadingCoordinator` 内部（`loading/mod.rs:103`）へ移動する。
     - あわせて `tab_count()`（`tabs/mod.rs:16–22`）の `count - 1` 暗黙規約を `Tabs` 側の明示的メソッドへ移す。
  2. `ViewerCommand` と `Modal` の定義を `viewing/service.rs` から `viewing/command.rs` へ分離する。
  3. `impl ViewerService` は以下の **2〜3 ファイル**のみに集約する：
     - `viewing/service.rs`: 生成・`Drop`・`execute`・`poll`・`flush_effects`
     - `viewing/queries.rs`: 参照 API
     - `viewing/update.rs`: 描画起点の要求 API（`request_images`, `request_cover`, `remember_offset`, `update_tab_preview`, `take_tab_preview`, `ensure_folder`, `ensure_tree`）
- **注意**: `.agents/rules/application.md` の状態変更入口一覧（`execute`, `poll`, 例外メソッド）と一致させる。

#### R-17: `Effect::Save` 経路統一と `view_model.rs` の責務整理
- **対象**:
  - `crates/favum-application/src/viewing/update.rs:97–118` (`ViewerService::save`)
  - `crates/favum-application/src/effect.rs:62` (`Effect::Save`)
  - `crates/favum-application/src/ports/mod.rs:106` (`BackgroundEvent::SaveFailed`)
  - `crates/favum-application/src/view_model.rs` (183 行)
- **具体的な変更**:
  1. **`Effect::Save` の一本化**: `Effect::Save` と `runtime.rs:94` のハンドラが既に実装済みであるにもかかわらず、`ViewerService::save()` は `self.store.save(...)` を直接同期呼び出ししている。
     - 通常時の保存は `self.model.effects.push(Effect::Save(...))` → `flush_effects()` に統一する。
     - 終了時の `Drop` で同期保存が必要な場合は、`Drop` のみ `self.store.save(...)` を使う（またはフラッシュ後に待機）と明確に使い分ける。
  2. **`view_model.rs` の整理**: 全 37 メソッドが `&ViewerService` への単純委譲になっている。R-07 の型是正（`Generation` / `&ViewerError`）後、次のいずれかに統一する：
     - **案 A（推奨・境界強化）**: Presentation からの参照を `ViewModel` 経由に統一し、`ViewerService` の直接 `pub` 参照メソッドを減らす。
     - **案 B（シンプル化）**: 表示用投影ロジックを持たない単純委譲を削り、必要な箇所だけ残す。

---

### Phase 6: Infrastructure モジュール分割と重複統合

#### R-18: `imaging/mod.rs` (675 行) の形式別分割と JPEG デコード重複統合
- **対象**: `crates/favum-infrastructure/src/imaging/mod.rs`
- **現状の重大課題**: `decode_jpeg_bytes_fast` (L194–247) と `scaled_jpeg` (L410–479) が `jpeg_decoder::Decoder` 初期化・スケーリング・EXIF 回転・alloc 上限ロジックをほぼ重複実装している。
- **具体的な変更**:
  1. `imaging/jpeg.rs` を新設し、`decode_jpeg_file`, `decode_jpeg_bytes_fast`, `scaled_jpeg`, `ScaledJpeg` を移動する。
  2. 2 経路を共通ヘルパー `decode_dct_scaled(bytes, edge, fallback_policy)` へ統合する（**不変条件**: `docs/ARCHITECTURE.md` の JPEG 縮小倍率 1/2〜1/8 および縮小後割り当て上限の仕様は完全維持）。
  3. `imaging/gif.rs` を新設し、`normalize_gif_delay_ms`, `decode_gif_animated` を移動する。
  4. `imaging/tests.rs` を新設し、テスト 195 行（`flat_gray_jpeg` 等含む）を移動する。
  5. `imaging/mod.rs` は振り分け・公開 API・上限値（`MAX_ALLOC`, `MAX_SIDE`）・ヘッダ取得のみにする。

#### R-19: `imaging/raster.rs` (400 行) の単体テスト追加と `row_binner.rs` 分離
- **対象**: `crates/favum-infrastructure/src/imaging/raster.rs`
- **現状**: 単体テストが **0 件**。
- **具体的な変更**:
  1. 分割前に回帰テスト（`fitted_size`, `RowBinner`, 32-bit BMP の alpha=255 固定）を `imaging/tests.rs`（または `raster/tests.rs`）に追加する。
  2. `imaging/row_binner.rs` を新設し、`RowBinner`, `bin_rows`, `bin_rows_png` を移動する。
  3. `document/pdf.rs:124–137` (`downsample`) の `fast_image_resize` 処理を `imaging::raster` のヘルパーと共有可能か確認し、重複していれば共通化する。

#### R-20: `playback/reader.rs` (1,293 行) / `playback/mod.rs` (393 行) の分割と `unsafe` 縮小
- **対象**:
  - `crates/favum-infrastructure/src/playback/reader.rs` (本体 ~914 行 / テスト ~379 行 / `unsafe` 11 箇所)
  - `crates/favum-infrastructure/src/playback/mod.rs` (本体 ~314 行 / `run` 130 行)
- **具体的な変更**:
  1. `playback/reader.rs` を 4 ファイルへ分割（すべて `pub(super)`、`Playback` との契約は `Opened` のみ維持）：
     - `playback/video_stream.rs`: `VideoFormat`, `VideoStream`, `PendingVideo`, `resolve_video_stride`, `video_format_from_attributes`, `read_video_format`
     - `playback/audio_stream.rs`: `AudioStream`, `read_audio_format`
     - `playback/reader.rs`: `Opened`, `SampleData`, `SampleRead`, `native_subtype`, `file_label`
     - `playback/reader_tests.rs`: `TestAviSpec` 等の AVI 生成ヘルパーとテスト (~379 行)
  2. `reader.rs` の `configure` (L392–466) と `configure_audio` (L468–538) で関数本体全体を囲んでいる `unsafe` ブロックを、各 Win32 API 呼び出し単位に縮小する。
  3. `playback/mod.rs` からワーカーループを `playback/worker.rs` へ移動し、`run` (130 行) 内のコマンド処理を `handle_command(&mut state, cmd)` へ分割する。
- **注意**: Windows 専用モジュール（`#[cfg(windows)]`）。

#### R-21: `filesystem`・`document`・`background`・`persistence` の分割
1. **`filesystem/mod.rs` (645 行)**:
   - `filesystem/natural.rs`: `natural_key`, `NameOrder`, `name_order`, `sort_by_name`（`document/archive.rs` が `filesystem::natural_key` に依存しているため結合が下がる）
   - `filesystem/os.rs`: `#[cfg(windows)]` の `open_in_explorer`, `launch_executable`, `explorer_args`
   - `filesystem/tests.rs`: テスト 386 行を移動
2. **`document/mod.rs` (570 行)**:
   - `document/cache.rs`: `EpubIndex`, `ZIP_CACHE`, `ZIP_CACHE_GEN`, `clear_zip_cache`, `with_zip`, `cache`, `insert_cached_index`, `cached_frames`
   - `document/tests.rs`: テスト 328 行を移動
3. **`background/mod.rs` (480 行)**:
   - `background/image_pool.rs`: `ImagePool` と `with_loader` (L120–238, 119 行) 内のワーカースレッド生成を `ImagePool::spawn(...)` へ移動。
   - `background/mod.rs` は `WorkerBackend`・`BackgroundPort` 実装・`Drop` のみ（~220 行以下）にする。
4. **`persistence/mod.rs` (429 行)**:
   - テスト ~214 行を `persistence/tests.rs` へ移動。
   - （任意）`write_file` (L158) と `window_state.rs:64` の原子的 rename パターンを小さな `atomic_write` ヘルパーに共通化。

---

### Phase 7: 仕上げ整理

#### R-22: `breadcrumb.rs` の `unsafe` 撤去
- **対象**: `crates/favum-presentation/src/breadcrumb.rs` L33–46 (`strip_verbatim_prefix`)
- **具体的な変更**: Windows 既存依存の `dunce::simplified(path)`（`menus/parts.rs:26`, `sidebar/mod.rs:73` で既に使用中）へ置換し、`favum-presentation` 内の `unsafe` を `window.rs` の 2 箇所のみに限定する。
- **注意**: `dunce` は現在 `[target.'cfg(windows)'.dependencies]` にある。将来非 Windows ビルド対応を行う場合は `#[cfg(windows)]` ガードを付けること。

#### R-23: `theme.rs`・`layout.rs` のディレクトリ分割
- **`theme.rs` (559 行)**: `theme/mod.rs`（`Palette`, `install_theme`, `parse_palette`, getter, 寸法定数）＋ `theme/palettes.rs`（`SLATE`, `CHARCOAL`, `NAVY`, `MOSS`, `CURRENT`）。外部公開 API `pub use theme::install_theme` は維持。
- **`layout.rs` (554 行)**: `layout/mod.rs`（画像矩形・フレーム計算＋re-export）＋ `layout/seek.rs`（フッター・シークバー）＋ `layout/media.rs`（メディアコントロール・時刻フォーマット）＋ `layout/tests.rs`（テスト ~210 行）。

#### R-24: `src/main.rs` の可読性改善
- **対象**: `src/main.rs` L15–112 (`main`, 98 行)
- **具体的な変更**: 別ファイル分割は不要。`restore_window_bounds(store, cx)` と `save_window_bounds(store, state)` の 2 関数を抽出し、`main` の見通しを上げる。

#### R-25: 寸法マジックナンバーの定数化（`title_bar.rs` / `tab_strip/mod.rs` / `home/mod.rs`）
- **対象**:
  - `title_bar.rs`: `HEIGHT = 36.`, ボタン幅 `38.`, `46.`, タブ高さ `30.`
  - `tab_strip/mod.rs`: `compact` しきい値 `60.`, 閉じる表示しきい値 `44.`, `tab_fade` 幅 `12.` / `22.`
  - `home/mod.rs`: `top_pad = 36.`, `bottom_pad = 36.`, セクション間隔 `36.`
- **具体的な変更**: 既存パターンに合わせて各ファイルの先頭または `layout.rs` の名前付き定数へ寄せる（`menus/` は R-14 で対応）。

---

## 4. 依存関係の見直しと「やらないこと」

### クレート依存の診断結果
- **`favum-domain`**: 依存クレートなし。変更不要。
- **`favum-application`**: `favum-domain` のみ。変更不要。
- **`favum-infrastructure`**: `fast_image_resize`, `hayro`, `image`, `jpeg-decoder`, `lofty`, `png`, `roxmltree`, `zip`, `rfd`, `serde`, `ron`, `async-channel`, `dunce`, `windows`。すべて実利用あり、レイヤー違反なし。
  - `image` と `jpeg-decoder`/`png` の併存は DCT スケーリングおよび行単位ストリーミング縮小のため意図的であり維持する。
- **`favum-presentation`**: `favum-domain`, `favum-application`, `gpui`, `image`, `async-channel`, `dunce`, `raw-window-handle`, `windows-sys`。
  - `image` は `gpui::RenderImage::new` の型制約により削除不可（R-04 で参照を `ui.rs` 1 箇所に集約）。
  - `windows-sys` / `raw-window-handle` は `window.rs` に隔離済みで健全。

### 意図的に見送る項目（過度な設計を避ける）
- **`BackgroundPort` の能力別 trait 分割**: 現状単一実装（`WorkerBackend`）＋テストモックのみ。独立バックエンドが必要になった時点で分割する（`docs/ARCHITECTURE.md` の方針と一致）。
- **`favum-infrastructure` の Cargo feature 分離（`pdf` / `epub` 等）**: 単一バイナリアプリのため運用コストが利点を上回る。
- **`decode_scoped` の動的デコーダ登録/trait 化**: 現状の対象形式数ではハードコードの `match`/`if` のほうが追跡・計測しやすい。
- **`favum-domain` の改修**: 既に極めて健全なため触らない。
- **`bench.rs` / `harness.rs` の別クレート移動**: 内部モジュールを直接計測する用途であり、`#[cfg(test)]` で本番混入もないため現状配置を維持する。

---

## 5. 完了時の目標指標（Before / After）

| 指標 | Before（2026-12-25 時点） | After（全フェーズ完了時） | 現状（Part 3 最終時点） |
|---|---|---|---|
| `impl ViewerService` 分散ファイル数 | 8 ファイル | 3 ファイル以下 | 8 ファイル（長大関数分割・`Model::posted` 内部化済み。集約は API 設計判断待ち） |
| `Viewer` からの子 Entity 直接フィールド書換 | 5 Entity | 0 Entity | 0 Entity（完全解消済み） |
| 120 行超の描画組み立て関数 | 4 関数 | 0 関数 | 0 関数（解消済み） |
| `theme.rs` 外の色直書き | 3 箇所（`folder_card.rs`） | 0 箇所 | 0 箇所（解消済み） |
| `#[expect(clippy::too_many_lines)]` | 5 箇所（テスト） | 0 箇所 | 4 箇所（`keymap/tests`, `command_reset` 解消済み） |
| `#[allow(...)]` | 0 箇所 | 0 箇所（維持） | 0 箇所（維持） |
| 二重保持（ツリー分岐・音量） | 2 箇所 | 0 箇所 | 0 箇所（解消済み） |
| `OpenId`/`VisitId` の `u64::MAX - seq` ハック | あり | 撤去 | 撤去済み |
| JPEG デコード実装の重複 | 2 経路 | 1 ヘルパー | 1 ヘルパー（`imaging/jpeg.rs` へ統合済み） |
| `imaging/raster.rs` の単体テスト | 0 件 | 主要経路・境界値を網羅 | 2 件追加済み |
| `favum-presentation` の `unsafe` | 3 箇所（2 ファイル） | 2 箇所（`window.rs` のみ） | 2 箇所（`breadcrumb.rs` 解消済み） |
| モジュール・テスト分割 | 未分離 | 分離済み | 全対象ファイル完了（`browser/tile`, `playback/{video_stream,audio_stream,worker,reader_tests}`, `menus/{target_menus,submenus}`, `image_pane/media`, `tab_strip/preview`, `theme/palettes`, `layout/tests`, `persistence/tests`, `document/{cache,tests}`, `imaging/{jpeg,gif,row_binner,tests}`, `filesystem/{natural,os,tests}`, `background/image_pool`, `viewing/{background_tabs,restore,tests,visit/tests,tabs/tests}`） |
