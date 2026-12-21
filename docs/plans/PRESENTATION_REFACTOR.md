# Presentation リファクタリング計画

状態: 検討中（2026-12-21）

対象: `crates/pixhive-presentation/src/`
規約根拠: `.agents/rules/rust.md`、`.agents/rules/presentation.md`

目的: 単なる行数分割ではなく、**責務の境界を揃えて「1 つの変更が 1 箇所で済む」「新しい UI 部品やメニューを追加しやすい」構成**にする。

---

## 見つかった構造上の問題（2026-12-21 調査）

### 1. `sidebar.rs` が隠れたハブになっている

6 つのモジュールが `sidebar::` を直接参照しており、`sidebar.rs` が 4 種類の責務を抱えている。

| 参照元 | 使っているもの |
| --- | --- |
| `browser.rs` | `folder_icon`, `document_icon`, `media_icon` |
| `image_pane.rs` | `media_icon` |
| `tab_strip.rs` | `folder_icon`, `SAND` |
| `title_bar.rs` | `SAND` |
| `home/mod.rs` | `folder_icon`, `SAND` |
| `nav_tree.rs` | `ROOT_INDENT`, `ROOT_LINE_LEFT`, `RULE`, `SAND`, `rule_color`, `nav_id`, `nav_bg`, `is_nav_selected`, `split_bracket_prefix`, `folder_icon`, `glyph` |

色・アイコン・ナビ計算・Sidebar 状態と描画が混在しているため、どこを変更しても `sidebar.rs` を経由して波及する。

### 2. `impl Viewer` が 12 ファイルに分散し、内部状態が漏れている

規約（`.agents/rules/rust.md`）は 1 型あたり 3 ファイルまで。現在は 12 ファイルで `impl Viewer` を書いており、各パネルが `self.service` / `self.menu` / 他 Entity へ直接アクセスしている。

- `lib.rs`（18 メソッド）、`seek_bar.rs`（16）、`nav_tree.rs`（9）、`volume.rs`（9）、`menus.rs`（7）、`sidebar.rs`（6）、`home/mod.rs`（6）、`browser.rs`（5）、`tab_strip.rs`（4）、`image_pane.rs`（3）、`breadcrumb.rs`（2）、`title_bar.rs`（2）
- `menus::Popup` の生成・代入も `lib.rs` / `browser.rs` / `nav_tree.rs` / `sidebar.rs` / `tab_strip.rs` / `title_bar.rs` に散らばっている。

### 3. `menus.rs` の変更箇所が二重化している

`MenuTarget` の高さ見積もり（`match target { ... => 76. }`）と項目組み立て（`list_menu`）が別の `match` に分かれており、`MenuTarget` を増やすと複数箇所を同期して直す必要がある（`#[expect(clippy::too_many_lines)]` も付いている）。

### 4. 本体 400 行超え / テスト 300 行超え

- 本体 400 行超え（8 件）: `nav_tree.rs`（782）、`sidebar.rs`（647）、`lib.rs`（647）、`browser.rs`（524）、`menus.rs`（520）、`image_pane.rs`（466）、`seek_bar.rs`（456）、`home/mod.rs`（437）
- テスト 300 行超え（3 件）: `keymap.rs`（750）、`tab_strip.rs`（540）、`image_cache.rs`（309）

---

## 目標とする責務境界

依存が一方向に流れるように整理する（循環やハブを作らない）。

```text
theme.rs / layout.rs  （色・寸法の単一ソース）
        ↓
icons.rs              （共通アイコン・FullPathTip など汎用 UI 部品）
        ↓
各パネルの純粋モデル    （GPUI 非依存の計算・状態判定・単体テスト）
        ↓
各パネルの描画・Entity  （自分の状態管理 + 描画 + ViewerCommand 発行）
        ↓
lib.rs (Viewer)       （子 Entity 接続・コマンド振り分け・poll・ルート組み立て）
```

設計原則:

1. **共通トークンは下位へ**: 色は `theme.rs`、寸法は `layout.rs`、汎用アイコンは `icons.rs`。他のパネル同士で色やアイコンを借り合わない。
2. **計算と描画を分ける**: `home/strip.rs` と同じ型を `nav_tree` / `seek_bar` / `browser` にも適用し、仕様変更や境界値テストを GPUI なしで完結させる。
3. **メニューやポップアップの入口を一本化**: `MenuTarget` の定義・高さ計算・項目生成を 1 箇所で対応させ、呼び出し側は `Viewer` 側の小さな入口（`open_menu` 等）またはイベント経由にする。
4. **変更に強い拡張ポイント**: 項目やコマンドを追加するときに「別の `match` や他パネルの定数」を直し忘れない構造にする。

---

## 段階的な進め方

各 Phase ごとに挙動不変を確認しながら進める（`pixhive-verify` スキルに沿って `cargo test` と `clippy`）。

### Phase 1: `sidebar.rs` ハブの解体と `theme` / `layout` / `icons` の確立（完了: 2026-12-21）

最も波及が広く、以降の分割がすべて楽になる土台作り。

1. `SAND` / `RULE` / `RULE_FAVORITES` → `theme.rs` へ移動。
2. `ROOT_INDENT` / `ROOT_LINE_LEFT` → `layout.rs` へ移動。
3. `folder_icon` / `document_icon` / `media_icon` / `glyph` → 新規 `icons.rs` へ移動し、`browser.rs` / `image_pane.rs` / `tab_strip.rs` / `home/mod.rs` / `nav_tree.rs` の `sidebar::` 参照を解消（`folder_icon` 内の色定数も `theme::TEXT_ICON` へ置換）。
4. `sidebar.rs` のナビ共通計算（`nav_id`, `nav_bg`, `is_nav_selected`, `rule_color`, `split_bracket_prefix`）と単体テスト → 新規 `nav_item.rs` へ分離し、`sidebar.rs` と `nav_tree.rs` の相互依存を解消。
   - `lib.rs` 以外から `sidebar::` への参照は 0 件になった。

### Phase 2: 肥大パネルの「純粋モデル / 描画」分離（完了: 2026-12-21）

1. **`nav_tree`（完了: 2026-12-21）**
   - `nav_tree/model.rs`: `NavRow`、`StickyNavItem`、`sticky_nav_items`、`sticky_nav_height`、`reveal_nav_offset`、`find_active_nav_index`、`visible_nav`、`should_expand_on_tree_click`、`collect_tree`、`nav_rows`、`NAV_*` 定数＋単体テスト。
   - `nav_tree/chrome.rs`: `sidebar_rule`、`section_break`、`nav_action_bar` を分離。
   - `nav_tree/mod.rs`: 389 行。行描画・sticky 描画・パネル組み立てのみ。
2. **`menus`（完了: 2026-12-21）**
   - `menus/parts.rs`: 共通パーツ（`panel` / `panel_width` / `item` / `submenu` / `separator` / `recent_row` / `wrapped_path`）。
   - `menus/target.rs`: `MenuTarget` / `Popup`（`reserve_height` を型に集約）。
   - `menus/mod.rs`: 366 行。`list_menu` の分岐を個別関数へ分離（`#[expect(clippy::too_many_lines)]` 解消）。
3. **`browser`（完了: 2026-12-21）**
   - `browser/state.rs`: `Browser` Entity・`visible`・`GridLayout`・`empty_list_message`＋単体テストを分離（`pub(crate)` で公開）。
   - `browser/mod.rs`: 396 行。スクロール完了タスクとグリッド描画・イベント登録のみ。
4. **`sidebar`（完了: 2026-12-21）**
   - `sidebar/state.rs`: `Sidebar` Entity・`NavSpec`・`FullPathTip`・コマンド補助＋単体テストを分離。
   - `sidebar/mod.rs`: 411 行（元 647 行）。
5. **`seek_bar` / `image_pane` / `home`（完了: 2026-12-21）**
   - `seek_bar/preview.rs`: `attach_seek_preview` を `&mut Viewer` に依存しない自由関数へ分離（`seek_bar/mod.rs`: 377 行）。
   - `image_pane/state.rs`: `ImagePane`・`SlotAnimation`・`Placement`・純粋判定と単体テストを分離（`image_pane/mod.rs`: 322 行）。
   - `home/state.rs`: `HomeState`・定数・`section_heading` を分離（`home/mod.rs`: 385 行）。
6. **長大テストの外出し（完了: 2026-12-21）**
   - `keymap/tests.rs`（747 行）、`image_cache/tests.rs`（306 行）へ分離済み。
   - ※ `tab_strip.rs` は `#[cfg(test)]` 付きの 3 行関数が途中にあったための誤計測で、実際のテスト本体は約 70 行のため対象外。

### Phase 3: `lib.rs`（647 行）と `impl Viewer` 分散の整理（一部完了: 2026-12-21）

- **`lib.rs` のルート入力ハンドラ分離（完了: 2026-12-21）**
  - `bind_root_events` / `handle_mouse_move` / `handle_mouse_up` / `handle_key_down` / `handle_left_down` / `handle_scroll` → 新規 `input.rs` へ分離（`lib.rs` は 649 → 362 行）。
- 各パネルの描画メソッドで `&mut Viewer` を不要にできるものを「必要な読み取り値 + `cx`（またはコールバック）」へ切り替え、`impl Viewer` が置かれるファイル数を削減する（進行中: 13 → 10 ファイル）。
  - `breadcrumb.rs`（完了: 2026-12-21）: `breadcrumb_segments` / `render_breadcrumb` を自由関数へ。
  - `title_bar.rs`（完了: 2026-12-21）: `nav_button` / `title_bar` を自由関数へ。
  - `menus/mod.rs`（完了: 2026-12-21）: `popup` 以下を `&ViewerService` + `submenu_open` を受け取る自由関数へ（`MainMenuContext` 導入で `too_many_arguments` 抑止も解消）。
  - 残り: `tab_strip.rs`, `volume.rs`, `home/mod.rs`, `browser/mod.rs`, `sidebar/mod.rs`, `nav_tree/mod.rs`, `image_pane/mod.rs`, `seek_bar/mod.rs`（＋ `lib.rs`, `input.rs`）。

---

## 検証方針

- 各ステップの後に `pixhive-verify` スキルに沿ってテスト・`clippy`・フォーマットを実行する。
- 仕様・操作の変更は含めないため、既存テストがそのまま通ることをもって回帰なしを確認する。
- Phase 完了ごとにこの計画書を更新し、完了後に仕様（`docs/ARCHITECTURE.md`）へ反映して計画書を削除する。
