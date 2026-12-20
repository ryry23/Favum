# リファクタ設計

[計画一覧・状態](README.md) · [設計](../ARCHITECTURE.md) · [検証](../TESTING.md) · [用語](../GLOSSARY.md) · [テスト整理](TEST_CLEANUP.md)

2026-12-21 作成。責務分離と肥大化を点検した結果をもとに、判断が必要だった点はおすすめの案で確定した。**操作・保存形式・見た目は変えない**。そのため `docs/SPEC.md` 配下の仕様本文は触らない。型の置き場所を変えたときは `docs/ARCHITECTURE.md` を、コード名を足すときは先に `docs/GLOSSARY.md` を更新する。

## 1. 目的

- 1つの型に状態と処理が集まっているところ（Application の `ViewerService`、Presentation の `Viewer`）をほどき、変更が届く範囲を狭くする。
- 途中で止まった移行の跡（未使用の型、重複した状態、素の `u64` の ID）を片付ける。
- 大きさと書き方の約束を規約にし、検査できるものは `verify.ps1` に載せて再発を防ぐ。

## 2. 確定した方針

| 論点 | 決定 | 理由 |
|---|---|---|
| 大きさの目安 | ファイルの本体（テストを除く）は 400 行、関数は 80 行（GPUI の要素組み立ては 120 行） | 今の超過は十数か所に限られ、現実的に収められる。組み立て関数はメソッドチェーンで縦に長くなるので枠を広げる |
| lint の入れ方 | **2回に分ける。** 先に `allow` から `expect` への置き換えと `unsafe` 関連の lint、最後に `too_many_lines` | 長い関数を分ける前に `too_many_lines` を入れると、一時しのぎの `expect` が十数件増えるだけになる |
| 大きな整理の順序 | **Application（`Tabs` の整理と `Deref` の撤去）を先、Presentation の分割を後** | Application には偽ポートと表駆動のテストが揃っていて、退行を機械で検出できる。公開 API は変えないので Presentation に影響しない。Presentation は `lib.rs`・`menus.rs`・`home.rs` にテストがなく、目視確認が要るので、API が落ち着いてから一度に行う |
| フォルダ選択中の操作制限 | 仕様（UI.md・VIEW.md の「フォルダ選択中は無効」）を正とし、判定は Application の `Modal::allows` の1か所にまとめる。許可表は仕様に合わせて狭め、Presentation は `is_picking()` の代わりにその判定を問い合わせる | 見える動作は今と同じ（今も Presentation がすべて止めている）。判定の場所が1つになる |

## 3. 規約

実装の段で `.agents/rules/` に書き写す。機械で検査できるものは verify に載せる。

### 3.1 大きさ

| 対象 | 目安 | 超えたら | 検査 |
|---|---|---|---|
| ファイルの本体 | 400 行 | 責務ごとに分ける。分けない理由があればファイル先頭のコメントに書く | レビュー |
| 関数 | 80 行（組み立て関数は 120 行） | 部分要素を返す関数や、計算だけの関数に分ける | `clippy::too_many_lines`（閾値 120） |
| テストモジュール | 300 行 | `<module>/tests.rs` に出す | レビュー |
| 1つの型の `impl` を置くファイル | 3 ファイルまで | 状態を集約に切り出し、その集約のメソッドにする | レビュー |

### 3.2 lint

`Cargo.toml` に `[workspace.lints]` を置き、各クレートで `[lints] workspace = true` にする。verify は今どおり `-D warnings` なので、warn の lint でもそのまま失敗する。

```toml
[workspace.lints.rust]
unsafe_op_in_unsafe_fn = "deny"

[workspace.lints.clippy]
# 第1段で入れる
allow_attributes = "warn"                 # allow ではなく expect を使う
allow_attributes_without_reason = "warn"
undocumented_unsafe_blocks = "warn"       # 既存の SAFETY ルールを機械で検査する
dbg_macro = "warn"
todo = "warn"
# 第2段で入れる
too_many_lines = "warn"
```

```toml
# clippy.toml（第2段で作る）
too-many-lines-threshold = 120
```

- 抑止は `#[expect(lint, reason = "...")]` だけにする。不要になると警告が出るので、今の `#[allow(dead_code)]` 37件のような消し忘れが残らない。

### 3.3 共通

- 世代、要求 ID、閲覧世代は `ids.rs` の newtype で受け渡す。`u64` に戻すのは保存形式と表示の直前だけ。
- クレートをまたぐエラーに `String` を使わない。境界では `ViewerError` を使う。Infrastructure の内部では、モジュールごとのエラー enum を使ってよい。
- 同じ事実を2つのフィールドに持たない。
- 名前は `docs/GLOSSARY.md` に従う。`Session`、`Page`、`Book`、`Listing`、`Preferences` は型名に使わない（`playback` の `struct Session` は改名の対象）。

### 3.4 Application

- 状態を変える入口は `ViewerCommand`（`execute`）と `poll`。例外は描画が起点の要求である `request_images`、`ensure_tree`、`request_cover`、`update_tab_preview`、`take_tab_preview`、`remember_offset` だけ。増やすときはこの一覧を更新する。
- `Effect` の flush は `new`／`execute`／`poll` の出口だけで行う。
- 新しい状態は `Model` に直接足さず、関係する集約（`Tabs`、`MediaState`、`PreviewState`、`TreeCache` など）に入れる。集約のフィールドは非公開にし、メソッドで操作する。添字の計算のような純粋な処理は集約のメソッドにして、単体テストを付ける。
- `ViewerService` に `Deref` を付けない。

### 3.5 Presentation

- 子 Entity のフィールドを `Viewer` から書き換えない。その Entity のメソッドを呼ぶ。
- 色は `theme.rs` の定数だけを使う。行の高さや余白などの寸法は、`theme.rs` か `layout.rs` の名前付き定数にする。
- 判定と計算（表示範囲、ドラッグ先、配置）は GPUI を使わない関数にしてテストする。
- 描画関数は「計算 → 組み立て → イベント登録」の順に並べる。組み立てが 120 行を超えたら部分要素ごとの関数に分ける。

### 3.6 Infrastructure

- `unsafe` は OS 境界ごとの小さなファイルに閉じ込める。
- 1つの形式や1つの OS API につき1ファイルを基本にし、`mod.rs` は振り分けと公開 API だけにする。

## 4. 設計

### 4.1 Application

#### `MediaState` への一本化

今は音量を `Model.volume`、`Model.media.volume`、`MediaState.volume` の3か所に持っている。`MediaState.snapshot` と `MediaState.request` は使われておらず、`#[allow(dead_code)]` で隠れている。

```rust
// viewing/media.rs
pub(super) struct MediaState {
    snapshot: MediaSnapshot,       // 最後に受理した再生状態。volume は持たせない
    volume: f32,                   // 唯一の音量
    volume_before_mute: Option<f32>,
    autoplay: bool,
}

impl MediaState {
    pub(super) fn set_volume(&mut self, next: f32) -> Option<f32>; // 変わったときだけ Some
    pub(super) fn toggle_mute(&mut self) -> Option<f32>;
    pub(super) fn accept(&mut self, snapshot: MediaSnapshot) -> Accepted; // Ended / Ready / Error
    pub(super) fn view(&self) -> MediaSnapshot;  // volume を埋めて返す（`media()` クエリ用）
}
```

- `Model.media` と `Model.volume` は消す。世代とパスの照合は `ViewerService` 側に残す（どれを現在とするかは閲覧状態が決めるため）。
- `change_volume` の途中の `flush_effects()` は消す。

#### ID の newtype

| 今 | 変更後 |
|---|---|
| `BackgroundPort::visit(id: u64, ..)` | `VisitId` |
| `scan_folder`／`scan_cover`／`scan_tree(epoch: u64, ..)`、`BackgroundEvent` の `epoch: u64` | `Epoch` |
| `BackgroundEvent::TabPreview { id: u64 }`、`TabPreviewRequest.id`、`PreviewState::accept(id: u64)` | `PreviewId` |
| `PendingOpen.id: u64`、`background_visit(id: u64)` | `OpenId` |
| `MediaPlayer::open(generation: u64)`、`playback`・`background` 内部の `generation: u64` | `Generation` |

全部の型に付いている `#[allow(dead_code)]` は外す。使われないメソッドは消す。

#### `Tabs` を用語集の定義どおりにする

用語集では `Tabs` を「表示順の閲覧タブと選択中タブの位置、背面で開く待ち行列」と定義している。実装では位置（`active`）と選択履歴（`mru`）が `Model` にあり、`tabs.rs` が添字を直接計算している（`move_tab`、`select_tab_with`、`close_tab` で同じ種類の補正を3回書いている）。

```rust
// viewing/background_tabs.rs
pub(super) struct Tabs {
    tabs: Vec<TabState>,       // 選択中以外。表示順
    active: usize,             // 選択中タブの表示位置
    mru: Vec<usize>,
    queue: VecDeque<PendingOpen>,
    sequence: OpenId,
}

impl Tabs {
    pub(super) fn count(&self) -> usize;                       // 背面 + 1
    pub(super) fn active(&self) -> usize;
    pub(super) fn get(&self, index: usize) -> Option<&TabState>; // 選択中は None
    pub(super) fn reorder(&mut self, from: usize, to: usize);   // mru と active の補正を含む
    pub(super) fn take_for_select(&mut self, index: usize) -> Option<TabState>;
    pub(super) fn put_back(&mut self, old: TabState, selected: usize);
    pub(super) fn close(&mut self, index: usize) -> Closed;     // Background / SwitchTo(TabState) / LastOne
    pub(super) fn insert_beside(&mut self, tab: TabState, foreground: bool) -> Option<TabState>;
}
```

- `ViewerService` 側（`tabs.rs`）は `suspend` → `Tabs` の操作 → `activate`／`reveal_current`／`save` という段取りだけを持つ。
- `swap_tab` で `contents`／`covers`／`branches` を引き継ぐ同じ形のループ3つは、`BrowserState` のメソッド（例: `hand_over(&mut self, old: &mut BrowserState, keep: Option<&Path>)`）にまとめる。
- 添字の補正は `Tabs` の単体テストで表駆動にする。今 `tabs.rs` にあるシナリオテストは、そのまま退行の検出に使う。
- 選択中のタブは引き続き `ViewerService.tab` に置く（用語集どおり）。

#### `Deref` の撤去

1. `impl Deref/DerefMut for ViewerService` を消し、コンパイルエラーの箇所を `self.model.x` に置き換える（機械的な置き換え）。
2. `Model` の各フィールドのうち、集約にまとめたもの（`tabs`、`media_state`、`preview`、`tree`）は、集約のメソッドだけで操作する。
3. `tests/architecture.rs` に「`Deref for ViewerService` が無いこと」を足す。

#### その他

- `effect.rs` の `Msg`（参照ゼロ）を消す。
- `Model.error: Option<String>` を `Option<ViewerError>` にし、`error()` クエリの中で文字列にする。`Result<Visit, String>` は `Result<Visit, ViewerError>` にする。
- `Modal::allows` の許可表を仕様に合わせる（§2）。`ViewerService` に `pub fn allows(&self, command: &ViewerCommand) -> bool` を足し、Presentation はこれを使う。

### 4.2 Infrastructure

```text
playback/
  mod.rs       MediaPlayer の公開 API、Command、コマンドスレッド run
  state.rs     今の Session（改名: Playback）。再生位置、時計、終了判定
  reader.rs    今の Opened。Media Foundation の Source Reader
  audio.rs     AudioOut（WASAPI）、scale_pcm
  mf.rs        reader_attributes、pcm_type、sample_bytes、variant_u64 などの補助
  engine.rs    cfg(windows) の Engine
  fallback.rs  cfg(not(windows)) の Engine
  cover.rs     （今のまま）
document/
  mod.rs       is_document、outline、decode_frame の振り分け、header
  epub.rs      EpubIndex、read_spine、join_zip、percent_decode
  archive.rs   zip/cbz（open_plain_zip、read_zip_images など）
  pdf.rs       （今のまま）
persistence/
  mod.rs       FileSettingsStore、data_dir、保存スロットと書き込みスレッド
  dto.rs       SettingsDto、NavDto、ModeDto、TabDto と From 実装
```

- `playback` の `Result<_, String>`（19か所）は `PlaybackError` enum にし、`MediaSnapshot.error` に入れる前に `ViewerError` に変換する。`document` と `imaging` も同様にする。
- ファイルを分けても `unsafe` の中身は変えない。移すときに、各ブロックに `SAFETY` コメントがあるかを `undocumented_unsafe_blocks` で確かめる。

### 4.3 Presentation

#### 子 Entity の操作をメソッドにする

```rust
impl TitleBar {
    pub(super) fn clear_hover(&mut self);   // hover_nav, hover_tab, tip_at
    pub(super) fn cancel_drag(&mut self);
}
impl ImagePane { pub(super) fn reset_clicks(&mut self); }
impl Sidebar   { pub(super) fn stop_resizing(&mut self); }
```

`Viewer::command` の「コマンドごとに一時状態を消す」処理は、GPUI を使わない分類関数とテストに分ける。

```rust
// layout.rs か新しい command_reset.rs
pub(super) struct Reset { seek: bool, volume: bool, tab_hover: bool }
pub(super) fn reset_for(command: &ViewerCommand) -> Reset;
```

6回ある `cx.subscribe(..., |viewer, _, command, cx| viewer.command(...))` は、`fn forward<E: EventEmitter<ViewerCommand>>(entity: &Entity<E>, cx: &mut Context<Viewer>)` にまとめる。

#### 大きな描画関数を分ける

| 今 | 変更後 |
|---|---|
| `browser.rs` `browse`（439行）、`tree_row`、`nav_rows`、`collect_tree`、`NavRow` | 新しい `nav_tree.rs` に `NavRow`、行の生成、表示範囲、表示位置の追従（計算はテスト付き）、ツリーパネルの組み立てを移す。`browser.rs` はサムネイル一覧だけにする |
| `menus.rs` `popup`（335行） | `MenuTarget` ごとに `main_menu`、`tab_menu`、`list_menu`、`recent_submenu` に分ける。`popup` は位置決めと振り分けだけにする |
| `lib.rs` `render`（323行） | `poll` と画像の取り込み、画面の枠計算（`layout.rs` の純粋な `Frame` 構造体）、部品の組み立ての3つに分ける |
| `title_bar.rs`（本体679行） | タブの幅計算・ドラッグ・ツールチップ・`tab_button` を `tab_strip.rs` に移す。`title_bar.rs` はバー全体、移動ボタン、ウィンドウ操作だけにする |
| `home.rs` `home_section`（274行） | `StripState` と慣性の計算を `home/strip.rs` に移し、組み立てを見出し・カード・スクロールに分ける |
| `image_pane.rs` の `too_many_arguments` 2件 | 配置の計算結果を `Placement` 構造体にまとめて渡す |

#### 色と寸法

- 直書きの `rgb(0x...)` 67か所を `theme.rs` の定数に置き換える。同じ値は同じ定数にまとめ、用途の名前を付ける（例: `BG_LIST`、`BG_TREE`、`BORDER_SUBTLE`）。
- 完了後、`tests/architecture.rs` で `theme.rs` 以外の `rgb(0x` と `rgba(0x` を禁止する。

### 4.4 文書とビルド設定

- `.agents/rules/application.md` の `#[path]` の説明を、今の構成（`viewing/mod.rs` 配下の通常モジュール、`Model` は `pub(super)`）に合わせる。
- `ARCHITECTURE.md` の `src/presentation/`（mod.rs）を `crates/pixhive-presentation/src/lib.rs` に直す。ファイルを分けた段ごとに、型の置き場所の記述も更新する。
- ルートの `Cargo.toml` の `[target.'cfg(windows)'.dependencies]` を外して、ビルドが通るか確かめる。通れば外す。必要なら `workspace = true` にしてバージョンの二重管理をやめる。

## 5. 段取り

各段は独立して入れられる単位にする。毎段 `./verify.ps1` を通す。

| 段 | 内容 | 主な対象 | 確認 |
|---|---|---|---|
| 1 | 文書のずれを直す。ルートの依存を整理する | `.agents/rules/application.md`、`ARCHITECTURE.md`、`Cargo.toml` | verify |
| 2 | 未使用を消し、`MediaState` に一本化する。`Msg` を消す | Application | verify |
| 3 | lint 第1段。`allow` を `expect(reason)` に置き換え、`unsafe` 関連の lint を入れる。規約 §3.1〜3.3 をルールに書き写す | 全クレート、`.agents/rules/rust.md` | verify |
| 4 | ID の newtype をポートとイベントまで通す。エラーを `ViewerError` で運ぶ | Application、Infrastructure | verify |
| 5 | `Tabs` に添字と待ち行列を集め、`BrowserState::hand_over` を作り、`Deref` を撤去する。規約 §3.4 をルールへ | Application | verify、`Tabs` の単体テスト追加 |
| 6 | `playback`／`document`／`persistence` を分け、`Session` を改名し、エラー enum を入れる | Infrastructure | verify、TESTING.md の動画・音声の手動確認 |
| 7a | 子 Entity のメソッド化、`reset_for`、`forward` | Presentation | verify |
| 7b | `nav_tree.rs` への分割 | Presentation | verify、一覧とツリーの手動確認 |
| 7c | `menus`／`render`／`tab_strip`／`home` の分割 | Presentation | verify、メニュー・タブ・ホームの手動確認 |
| 7d | 色を `theme.rs` へ移し、直書きを検査で禁止する | Presentation、`tests/architecture.rs` | verify、見た目の目視比較 |
| 8 | lint 第2段（`too_many_lines`）。残る超過は分けるか `expect(reason)` を付ける。規約 §3.5〜3.6 をルールへ | 全クレート | verify |
| 9 | フォルダ選択中の判定を `Modal::allows` に一本化する | Application、Presentation | verify、許可表テストの更新、フォルダ選択の手動確認 |

```mermaid
flowchart LR
  s1["1 文書"] --> s2["2 未使用と MediaState"] --> s3["3 lint 第1段"] --> s4["4 ID とエラー"] --> s5["5 Tabs と Deref"]
  s4 --> s6["6 Infrastructure 分割"]
  s5 --> s7a["7a Entity メソッド化"] --> s7b["7b nav_tree"] --> s7c["7c 描画分割"] --> s7d["7d 色"]
  s6 --> s8["8 lint 第2段"]
  s7d --> s8 --> s9["9 選択中の判定"]
```

- 6 は 5 と並行してよい（触るクレートが違う）。
- ImageCache、読み込み順序、デコードには触れないので、`scripts/bench.ps1` の比較は不要。6 で `background` に手を入れる場合だけ前後を比べる。
- コード名を足すとき（`PlaybackError`、`Reset`、`Placement`、`Frame`、`nav_tree` など）は、その段の最初に `docs/GLOSSARY.md` を更新する。

## 6. 完了条件

- `#[allow(` が 0 件（すべて `#[expect(..., reason = ...)]`）。
- 本体 400 行を超えるファイルは、理由をコメントに書いたものだけ。
- 120 行を超える関数は 0 件（`too_many_lines` が通る）。
- ポートとイベントに素の `u64` の ID が無い。クレートをまたぐ `Result<_, String>` が無い。
- `ViewerService` に `Deref` が無い。`impl ViewerService` を置くファイルは今より減っている。
- Presentation に `theme.rs` 以外の色の直書きが無い。
- `.agents/rules/` に規約が書き写され、`ARCHITECTURE.md` の型の置き場所が実装と一致している。
- 全部終わったらこの計画書を消し、計画一覧から外す。

## 付録: 点検で見つけた数値（2026-12-21）

行数は最初の `#[cfg(test)]` より前を本体として数えた。関数の長さは rustfmt の字下げで閉じ括弧を探した概算。

| 本体行 | テスト行 | ファイル |
|---:|---:|---|
| 1061 | 74 | `infrastructure/src/playback/mod.rs` |
| 810 | 46 | `presentation/src/browser.rs` |
| 679 | 70 | `presentation/src/title_bar.rs` |
| 622 | 0 | `presentation/src/lib.rs` |
| 549 | 83 | `presentation/src/sidebar.rs` |
| 520 | 1120 | `application/src/viewing/tabs.rs` |
| 503 | 0 | `presentation/src/home.rs` |
| 479 | 0 | `presentation/src/menus.rs` |
| 423 | 152 | `infrastructure/src/persistence/mod.rs` |

| 行数 | 関数 |
|---:|---|
| 439 | `browser.rs` `browse` |
| 335 | `menus.rs` `popup` |
| 323 | `lib.rs` `render` |
| 274 | `home.rs` `home_section` |
| 264 | `title_bar.rs` `title_bar` |
| 192 | `title_bar.rs` `tab_button` |
| 186 | `update.rs` `execute_command`（`match` の振り分けなので、分割は必須にしない） |
| 156 | `sidebar.rs` `nav_row` |
| 147 | `image_pane.rs` `attach_images` |
| 144 | `browser.rs` `tree_row` |
| 138 | `restore.rs` `restore_next` |
| 124 | `playback/mod.rs` `run` |

- `#[allow(dead_code)]` 37件、`#[allow(clippy::too_many_arguments)]` 2件。
- `impl ViewerService` があるファイルは8つ。`Model` のフィールドは20個で、すべて `pub(super)`。
- Presentation から `ViewerService` を呼んでいる箇所：`view_model()` が152回、描画が起点の要求が6種類。
- `Result<_, String>` が39か所（うち `playback` に19）。`error = Some(...)` が14か所。
- Presentation の色の直書きが67か所、`px(数値)` が111か所。
