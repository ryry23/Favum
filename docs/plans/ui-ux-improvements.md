# UI/UX 改善設計書

最終更新：2026-12-26。状態：**完了**。

[計画一覧](README.md) · [現行仕様](../SPEC.md) · [設計](../ARCHITECTURE.md)

## 目的と方針

Favum の設計原則（「機能や装飾より、操作の少なさと応答性を優先する」「常時表示のツールバー・ファイル名・アニメーションを増やさない」）を維持したまま、キーボード操作の一貫性、オンデマンドな視認性、タブ・ナビゲーションの整理性を引き上げる。

- 検討当初に挙げた「初期ホーム 0 件時の `Ctrl+O` ヒント」は `crates/favum-presentation/src/text.rs`（`HOME_EMPTY_HINT`）で実装済みのため本計画の対象外とする。
- 本設計は以下 9 項目を対象とする。

## 対象項目一覧

| # | 項目 | 主な対象レイヤー | 実装フェーズ |
| --- | --- | --- | --- |
| 1 | タブショートカット補完（`Ctrl+T` / `Ctrl+1`〜`9`） | Presentation | Phase 1 |
| 2 | 一覧・閲覧の高速移動（`Home` / `End` / `PageUp` / `PageDown`） | Presentation / Application | Phase 1 |
| 3 | 「表紙を単独表示」のキーボード切替（`0`） | Presentation | Phase 1 |
| 4 | サイドバーの一時折りたたみ（`Ctrl+B`・三本線メニュー・永続化） | Application / Infrastructure / Presentation | Phase 2 |
| 5 | 画像・書籍シークバーのホバー／ドラッグ中のみ位置番号を表示 | Presentation | Phase 3 |
| 6 | パンくず省略（`…`）のツールチップと祖先ドロップダウン | Presentation | Phase 3 |
| 7 | タブ右クリックに「他のタブを閉じる」「右側のタブを閉じる」を追加 | Application / Presentation | Phase 4 |
| 8 | エラーバナーをクリックおよび `Esc` で閉じる | Application / Presentation | Phase 4 |
| 9 | ホーム画面でのキーボード選択・開閉 | Presentation | Phase 4 |

---

## 各項目の詳細仕様

### 1. タブショートカット補完（`Ctrl+T` / `Ctrl+1`〜`9`）

#### 操作仕様
- **`Ctrl+T`**（全画面・メニュー表示中・フォルダ選択中以外）：
  - タブ列右端の「＋」ボタンと同じく `ViewerCommand::NewHomeTab` を発行し、末尾にホームタブを追加して前面で選ぶ。
  - タブ追加直後の 600ms アクセント強調も「＋」ボタンと同様に適用する。
- **`Ctrl+1`〜`Ctrl+8`**（全画面・メニュー表示中・フォルダ選択中以外）：
  - 1 始まりで該当位置（`0..8`）のタブが存在すれば `ViewerCommand::SelectTab(index)` で切り替える。存在しない番号は無視する。
- **`Ctrl+9`**（全画面・メニュー表示中・フォルダ選択中以外）：
  - タブが 1 枚以上あるとき、末尾のタブ（`tab_count - 1`）へ切り替える。
- タイトルバー「＋」ボタンのツールチップを `新しいタブ (Ctrl+T)`（`text::NEW_TAB`）へ揃える。

#### 変更対象
- `crates/favum-presentation/src/keymap/mod.rs`：アクション定義・バインディング・`resolve_key` 追加。
- `crates/favum-presentation/src/text.rs`：`NEW_TAB` ツールチップ文言。

---

### 2. 一覧・閲覧の高速移動（`Home` / `End` / `PageUp` / `PageDown`）

#### 操作仕様
- **フォルダ一覧**（メニュー表示中・フォルダ選択中・全画面以外）：
  - `Home`：先頭項目（`0`）を選択し、スクロール位置を先頭へ追従する。
  - `End`：末尾項目（`item_count - 1`）を選択し、スクロール位置を末尾へ追従する。
  - `PageUp` / `PageDown`：表示領域の高さに収まる行数 `page_rows = (viewport_height / pitch).floor().max(1.0) as usize` を基準に、`±(page_rows * columns)` だけ選択を移動（範囲外は先頭／末尾にクランプ）し、選択項目を表示範囲へ追従する。
  - 空フォルダ（`item_count == 0`）では無操作。
- **画像・書籍表示**（メニュー表示中・フォルダ選択中以外、動画・音声は対象外）：
  - `Home`：先頭の表示単位（`index = 0`）へ移動する（`ViewerCommand::Seek(0)`）。
  - `End`：末尾の表示単位（`view_count - 1` を含む単位）へ移動する（`ViewerCommand::Seek(view_count - 1)`）。
  - `PageUp` / `PageDown`：前／次の表示単位へ移動する（`Previous` / `Next`、端での循環は通常送りと同一）。
- 既存の `←`/`→`/`↑`/`↓` や見開き方向（右開き時の左右反転）は変更しない。

#### 変更対象
- `crates/favum-presentation/src/keymap/mod.rs`：`KeyContext` に一覧の `item_count` / `page_rows` / `view_count` を追加し、`Home` / `End` / `PageUp` / `PageDown` を解決。
- `crates/favum-presentation/src/input.rs`：GPUI アクションハンドラ接続。

---

### 3. 「表紙を単独表示」のキーボード切替（`0`）

#### 操作仕様
- **有効条件**：画像・書籍の閲覧中かつ見開き表示中（`DisplayMode::ToLeft` または `DisplayMode::ToRight`）、メニュー表示中・フォルダ選択中・キー長押し（`is_held`）以外。
  - 1 枚表示（`DisplayMode::Single`）および動画・音声表示中は無効。
- **動作**：`0` キー押下で `spread_cover` を反転し、`ViewerCommand::SetSpreadCover(!current)` を発行する。
- 既存の `1` / `2` / `3`（1 枚 / 見開き右開き / 見開き左開き）と並んだキー体系とし、右クリック「表示モード ▶ 表紙を単独表示」のショートカット表記にも `0` を添える。
- `Ctrl+0` は引き続きフォルダ一覧でのサムネイル枠リセット（224px）のまま維持する（修飾キーなし `0` と競合しない）。

#### 変更対象
- `crates/favum-presentation/src/keymap/mod.rs`：`ToggleSpreadCover` アクション・`resolve_key` 追加。
- `crates/favum-presentation/src/menus/submenus.rs`：「表紙を単独表示」行にショートカットヒント `0` を表示。

---

### 4. サイドバーの一時折りたたみ（`Ctrl+B`・三本線メニュー・永続化）

#### 操作仕様
- **トグル入口**：
  1. キーボードショートカット **`Ctrl+B`**（全画面・メニュー表示中・フォルダ選択中以外）。
  2. 三本線メニューに **`サイドバーを表示` / `サイドバーを隠す`**（ショートカット表記 `Ctrl+B`）を追加する。配置は「最近のフォルダ ▶」の下、区切り線の上とする。
- **折りたたみ時の見た目・レイアウト**：
  - サイドバー本体および境界リサイズバーを非表示にし、メイン領域（ホーム・パンくずバー・一覧・画像/書籍/メディア表示領域・フッター）を左端 `x = 0` から全幅で描画する。
  - タイトルバーのタブ開始位置は、左端 4 ボタン（`☰ ← → ↑`）の幅（`4 * 38 = 152px`）を維持する（現在の「ライブラリ・ブックマーク 0 件でサイドバー非表示時」と同じ挙動）。
  - サイドバーの幅設定（`Sidebar::width`）は折りたたみに伴って破棄せず、再表示時に元の幅へ復元する。
- **ライブラリ・ブックマークが両方 0 件のとき**：
  - 現行仕様どおりサイドバーは描画しない（設定値 `sidebar_visible` 自体は変更しない）。
- **保存・復元**：
  - `AppSettings` に `sidebar_visible: bool`（初期値 `true`）を追加し、`app-settings.ron` に保存・復元する。
  - 旧設定ファイルにキーが無い場合は `true`（表示）として読み込む。
- **ナビゲーションとの整合**：
  - 折りたたみ中にライブラリ追加（`Ctrl+O`）やタブ切替を行っても、自動的にサイドバーを強制展開しない（ユーザーの折りたたみ意思を尊重する）。

#### 変更対象
- `crates/favum-application/src/settings/mod.rs`：`AppSettings::sidebar_visible` 追加。
- `crates/favum-infrastructure/src/persistence/dto.rs`：`SettingsDto::sidebar_visible`（`#[serde(default = "default_true")]`）追加と双方向変換。
- `crates/favum-application/src/viewing/`：`Model::sidebar_visible`、`ViewModel::sidebar_visible()`、`ViewerCommand::ToggleSidebar` 追加（変更時に `save_settings`）。
- `crates/favum-presentation/src/`：`nav_tree/mod.rs`（非表示時に `None` を返す）、`title_bar.rs`（折りたたみ時の `split` 計算）、`menus/mod.rs`（三本線メニュー項目）、`keymap/mod.rs`（`Ctrl+B`）、`text.rs`（メニュー文言）。

---

### 5. 画像・書籍シークバーのホバー／ドラッグ中のみ位置番号を表示

#### 操作仕様
- **表示タイミング**：画像・書籍のシークバーをホバーまたはドラッグしている間だけ表示する。通常表示中・全画面の非表示中は出さない（常時表示しない制約を維持）。
- **表示フォーマット**（タブプレビューの進捗表記と統一）：
  - 1 枚表示または見開きの単独ページ：
    - 画像：`{n}/{total}`（例：`42/180`）
    - 書籍：`{n}/{total}p`（例：`42/180p`）
  - 見開き 2 枚組（`first..=second`、1 始まり）：
    - 画像：`{first}–{second}/{total}`（例：`42–43/180`）
    - 書籍：`{first}–{second}/{total}p`（例：`42–43/180p`）
- **配置・見た目**：
  - [seek_bar/preview.rs](file:///c:/Users/Ryo/Documents/GitHub/Favum/crates/favum-presentation/src/seek_bar/preview.rs) のプレビューカード下端に、高さ `20px` 程度の暗い半透明帯またはプレビュー直下のコンパクトなピル（角丸 `theme::RADIUS_SM`、背景 `theme::bg_seek_rail()`、文字 `theme::text_primary()` / `text_xs`）として配置する。
  - サムネイル画像に被らないようプレビュー枠の下に 1 行分確保し、カード全体が `footer_top - 8px` より上に収まるように高さを計算する（狭いウィンドウでプレビュー画像が縮む場合もラベルは崩れない）。
  - プレビュー画像が読み込み中／失敗のときも番号は即座に表示する。

#### 変更対象
- `crates/favum-presentation/src/seek_bar/preview.rs`：ラベル生成関数（単体テスト可能に分離）とレイアウト調整。

---

### 6. パンくず省略（`…`）のツールチップと祖先ドロップダウン

#### 操作仕様
- **前提**：[breadcrumb.rs](file:///c:/Users/Ryo/Documents/GitHub/Favum/crates/favum-presentation/src/breadcrumb.rs) の `visible_segments` が先頭側の祖先セグメントを省略したとき（`truncated == true`）のみ、`…` をインタラクティブ要素にする。
- **ホバー**：
  - `…` にホバーすると、起点から省略された末尾の祖先までの相対パス（例：`起点 › フォルダA › フォルダB`）をツールチップ表示する。
  - ホバー時は他のパンくず項目と同じく背景ハイライトとポインタカーソルを付ける。
- **クリック（ドロップダウン）**：
  - `…` を左クリックすると、省略された祖先セグメント一覧（起点から深い順、各項目はフォルダ名）をパンくず直下にドロップダウンメニューとして表示する。
  - ドロップダウン各項目の操作は通常のパンくず項目と揃える：
    - **左クリック**：今のタブでそのフォルダへ移動（サイドバー表示中なら展開・選択・追従）。
    - **中クリック**：右隣の背面の新しいタブで開く。
  - 閉じる条件：項目選択、メニュー外クリック、`Esc`、タブ切替、フォルダ移動、ウィンドウリサイズ。
  - 既存の `Viewer::menu`（`menus::Popup`）と同じオーバーレイ機構に乗せることで、他メニューとの排他制御や `Esc` 優先順を一元化する。
- **無効条件**：フォルダ選択中（`is_picking()`）および全画面中は無効。

#### 変更対象
- `crates/favum-presentation/src/breadcrumb.rs`：`visible_segments` が省略側スライス `&segments[..start]` も返せるよう調整し、`…` ボタンのホバー・クリック処理を追加。
- `crates/favum-presentation/src/menus/target.rs` / `target_menus.rs`：`MenuTarget::BreadcrumbHidden(Vec<(String, PathBuf)>)` を追加して既存ポップアップ基盤で描画。

---

### 7. タブ右クリックに「他のタブを閉じる」「右側のタブを閉じる」を追加

#### 操作仕様
- **メニュー構成**（タブ右クリック時、上から順）：
  1. `閉じる`（既存。最後の 1 枚がホームタブのときは操作しても閉じない現行仕様を維持）
  2. `他のタブを閉じる`（`tab_count > 1` のときのみ表示）
  3. `右側のタブを閉じる`（`index + 1 < tab_count` のときのみ表示）
  4. 区切り線（エクスプローラ項目がある場合）
  5. `エクスプローラで開く` / `エクスプローラで表示`（ホーム以外、既存）
- **「他のタブを閉じる」（`CloseOtherTabs(index)`）**：
  - 対象 `index` のタブだけを残し、他のタブ（先頭のホームタブを含む）をすべて閉じる。
  - アクティブタブが閉じられた場合は、残った対象タブをアクティブにする（`reveal_current` を実行）。
- **「右側のタブを閉じる」（`CloseTabsToRight(index)`）**：
  - `index + 1 .. tab_count` のタブ（ホームタブを含む）をすべて閉じる。
  - アクティブタブが閉じられた場合は、対象 `index` のタブをアクティブにする（`reveal_current` を実行）。アクティブタブが `<= index` の場合はアクティブタブを維持する。
- **仮タブ・復元履歴（`Ctrl+Shift+T`）**：
  - 閉じられたタブのうち仮タブは `cancel_pending` で読み込みを破棄し、復元履歴には積まない（単一クローズと同一）。
  - 本タブは左から右の順（または閉じた順で直近が先頭になるよう一貫した順）に既存のクローズ履歴（最大 20 件）へ積む。`Ctrl+Shift+T` で順に復元できる。
  - MRU 履歴から閉じられたタブの参照を取り除く。
  - 設定保存（`save_settings`）は一括処理の最後に 1 回だけ行う。

#### 変更対象
- `crates/favum-application/src/viewing/background_tabs/mod.rs`：一括クローズ・MRU 更新ロジックと単体テスト。
- `crates/favum-application/src/viewing/tabs/mod.rs`：`close_other_tabs` / `close_tabs_to_right` 実装。
- `crates/favum-application/src/viewing/service.rs`：`ViewerCommand::CloseOtherTabs(usize)` / `CloseTabsToRight(usize)` 追加。
- `crates/favum-presentation/src/menus/target_menus.rs` / `target.rs` / `text.rs`：メニュー項目と表示条件。

---

### 8. エラーバナーをクリックおよび `Esc` で閉じる

#### 操作仕様
- **クリックで閉じる**：
  - [browser/tile.rs](file:///c:/Users/Ryo/Documents/GitHub/Favum/crates/favum-presentation/src/browser/tile.rs#L89-L101) の `list_error_banner` にホバー表示とクリックイベントを付け、左クリックで `ViewerCommand::DismissError` を発行してエラーを消去する。
  - バナー右端に控えめな `×` アイコンを添え、閉じられることを視覚的に示す（ホバー時の強調のみ、常時アニメーションなし）。
  - クリックイベントは `cx.stop_propagation()` し、背面のサムネイルが開かないようにする。
- **`Esc` 優先順**：
  - 現行の優先順（[INPUT.md](file:///c:/Users/Ryo/Documents/GitHub/Favum/docs/INPUT.md)）：
    `シークバーのドラッグ取消 → メニューを閉じる → 全画面解除 → 一覧復帰 → 親フォルダへ移動`
  - ここに **エラーバナーを閉じる** を「全画面解除」の後・「一覧復帰／親フォルダへ移動」の前に挿入する（一覧画面でエラーが出ているときに `Esc` を押すと、まずエラーが消え、意図せず親フォルダへ移動するのを防ぐ）。

#### 変更対象
- `crates/favum-application/src/viewing/service.rs` / `update.rs`：`ViewerCommand::DismissError` 追加（`model.error = None`）。
- `crates/favum-presentation/src/browser/tile.rs`：`list_error_banner` をクリック可能な `Stateful<Div>` へ変更。
- `crates/favum-presentation/src/input.rs` / `keymap/mod.rs`：`Esc` 処理にエラー消去ステップを追加。

---

### 9. ホーム画面でのキーボード選択・開閉

#### 操作仕様
- **対象**：ホームタブ表示中（メニュー表示中・フォルダ選択中・全画面以外）で、ブックマークまたはライブラリが 1 件以上あるとき。
- **選択モデル**：
  - `HomeState` に `selection: Option<usize>` を保持する（セッション内の一時 UI 状態。永続化しない）。
  - インデックスは「ブックマーク（`0..bookmarks.len()`）→ ライブラリ（`bookmarks.len()..total`）」の通し番号で管理する。件数が減った場合は範囲内にクランプ、0 件なら `None`。
- **キー操作**：
  - `←` / `→`：同じセクション内、または端で次／前セクションへ連続移動（先頭・末尾で止める）。未選択時は `0` を選択。
  - `↑` / `↓`：現在列を保って 1 行上／下へ移動。セクション境界をまたぐときは、隣接セクションの対応列（行が短い場合はその行の末尾）へ移動する。
  - `Home` / `End`：先頭（`0`）／末尾（`total - 1`）へ移動。
  - `PageUp` / `PageDown`：1 画面分の行数だけ上下移動。
  - `Enter`：選択中カードを開く（ブックマークなら `OpenBookmark`、ライブラリなら `OpenLibrary`）。未選択時に `Enter` を押した場合は先頭（`0`）を開く（一覧画面の `list_selection.unwrap_or(0)` と同じ挙動）。
- **見た目・スクロール追従**：
  - 選択中カードは一覧タイルと同じくアクセント色細枠（`theme::sand()`）で示す。
  - キーボード移動後は選択カードが表示領域内に収まるよう `HomeState` の縦スクロール位置を追従させる。
  - ドラッグ並び替え開始時や別タブへ切り替えて戻ったときの整合性を保つ（ドラッグ完了時は移動先インデックスへ選択を追従）。

#### 変更対象
- `crates/favum-presentation/src/home/state.rs`：`selection` 管理、セクション横断の上下左右・ページ移動計算、スクロール追従計算（純粋関数として単体テスト）。
- `crates/favum-presentation/src/home/mod.rs`：選択枠の描画とキーボード操作連携。
- `crates/favum-presentation/src/keymap/mod.rs` / `input.rs`：ホーム画面での矢印・`Home`/`End`/`PageUp`/`PageDown`/`Enter` 有効化。

---

## ドキュメント更新対象（実装時）

各フェーズの実装に合わせて以下を更新する：
- `docs/INPUT.md`：キーボード操作表（`Ctrl+T`, `Ctrl+1`〜`9`, `Ctrl+B`, `0`, `Home`/`End`/`PageUp`/`PageDown`, `Esc` 優先順）、三本線メニュー、タブ右クリックメニュー。
- `docs/NAV.md`：サイドバーの折りたたみ・保存復元、タブ一括クローズの振る舞い。
- `docs/UI.md`：パンくず省略のホバー・ドロップダウン、ホーム画面のキーボード操作、エラーバナー。
- `docs/VIEW.md`：シークバーホバー／ドラッグ時の位置番号表示、見開き時の `0` キー。
- `docs/SPEC.md`：保存・復元対象にサイドバー表示状態を追加。

---

## 実装フェーズ分割案（1 コミット＝関心単位）

1. **Phase 1（キーボード操作拡充）**：項目 1・2・3（`Ctrl+T` / `Ctrl+1`〜`9`、`Home`/`End`/`PageUp`/`PageDown`、`0`）
2. **Phase 2（サイドバー折りたたみ）**：項目 4（設定永続化・`Ctrl+B`・三本線メニュー・レイアウト）
3. **Phase 3（オンデマンド視認性）**：項目 5・6（シークバー位置番号・パンくず省略ツールチップ＆ドロップダウン）
4. **Phase 4（タブ整理・エラー操作・ホーム操作）**：項目 7・8・9（タブ一括クローズ・エラーバナー消去・ホームキーボード操作）

## 検証計画

- **自動テスト**：
  - `favum-application`：`CloseOtherTabs` / `CloseTabsToRight`（MRU・仮タブ・復元履歴・ホーム含む）、`ToggleSidebar`、`DismissError`、設定 DTO ラウンドトリップ（旧設定互換含む）。
  - `favum-presentation`：`keymap` の全追加キー解決、シークバー位置ラベル生成、パンくず省略スライス計算、`HomeState` のセクション横断移動・スクロール追従。
  - 各フェーズ完了時に `./verify.ps1 -Fast` を実行して全検査を通す。
- **手動確認（UI 挙動）**：
  - サイドバー折りたたみ時のウィンドウリサイズ・タブドラッグ・再起動復元。
  - シークバーの全画面浮きフッターおよび見開き（右開き／左開き）での番号表示位置。
  - 深い階層のパンくず省略 `…` からの左クリック／中クリック遷移。
  - ホーム画面のブックマーク＋ライブラリ混在時のキーボード移動・スクロール追従。
