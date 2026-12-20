# アーキテクチャ改修設計

[計画一覧・状態](README.md) · [現行設計](../ARCHITECTURE.md) · [用語](../GLOSSARY.md) · [検証](../TESTING.md)

2026-12-20 合意。操作と保存形式は変えない構成変更。各段階は単独でマージできる。仕様（`docs/SPEC.md` 配下）は触らない。

## 現在の進捗（2026-12-20）

`e1d3f5f`〜`71d7885` で、`pixhive-domain` / `pixhive-application` / `pixhive-infrastructure` / `pixhive-presentation` の4クレート化まで完了。

- **段階1（完了）**: `ids.rs`（`VisitId` / `PreviewId` / `OpenId` / `Epoch` / `Generation` を適用済み）、`error.rs`（`ViewerError`）、`window_state.rs`（`main.rs` から移行・単体テスト済み）、`tests/architecture.rs` の強化（`80cb967`）
- **段階2（完了）**: `tab_content.rs` / `tabs.rs` 追加、`TabContent` / `Tabs` の導入（`80cb967`）
- **段階3（完了）**: `domain/library.rs` の `Library` を `ViewerService` に本移行（`eea5fae`）
- **段階4（完了）**: `effect.rs` / `EffectRunner` トレイト、`runtime.rs`（`Runtime`）追加、`BackgroundEvent::Media` / `SaveFailed` 追加、`Runtime::poll` の差分検知、`ViewerService` を `Box<dyn EffectRunner>` のみに切替、`src/main.rs` を `Runtime::new` 経由に切替、`crates/pixhive-application` 内の `self.backend` 直接呼び出しを 0 件化、`harness.rs` に `FakeRunner` と `impl EffectRunner for FakeBackend` を追加（`80cb967`, `2b88a01`, `4ff7902`, `d759522`＋今回分）
- **段階5（一部完了）**: `viewing/service.rs` の `#[path]` 4件を通常モジュール化（`ada4911`）、`Modal::PickingFolder` / `Modal::allows` 追加と `execute` 入口での適用・冗長ガード削除（`3e6c7db`, `793dac8`, `7e4d981`）、`ViewerService` から `Model` 構造体を切り出し（`5d50807`）、`tree.rs`（`TreeCache`）・`preview.rs`（`PreviewState`）・`media.rs`（`MediaState`）を `Model` へ本移行（`ed1369a`）、`library.rs` へお気に入り・指定フォルダ・ナビ開閉を切り出し。残り: `execute` / `queries` の切り出し（`service.rs` の薄い shell 化）
- **段階6（一部完了）**: `view_model.rs` / `presentation/text.rs`（単体テスト済み）追加、`ViewerService::view_model` と `tab_label` の追加（`d1dfbf9`）、Presentation の参照系呼び出しを `ViewModel` 経由へ切替、`keymap.rs` に GPUI `actions!` / `key_bindings()` を追加・登録済み。残り: 子 Entity 化
- **段階7（完了）**: Cargo workspace 化（`pixhive-domain` / `pixhive-application` / `pixhive-infrastructure` / `pixhive-presentation` の4クレートへ切り出し、`tests/architecture.rs`・`verify.ps1`・`scripts/verification-plan.ps1`・`scripts/test-verification-plan.ps1` を新配置へ更新）（`c767128`, `71d7885`）

- **段階1の `window.ron`（`WindowStateStore`）で必ず含める単体テスト一覧**: 往復、壊れた値、非有限値（NaN、無限大）、範囲外（幅360未満、32768超、高さ240未満、32768超）、ファイルなし、親フォルダなしのパス、最大化フラグ。

## 決定事項

- Clean Architecture の依存方向（Presentation → Application → Domain ← Infrastructure）は維持する。
- Application の内部を **Elm Architecture（TEA）** にする。状態の更新は `Msg` を受けて `Effect` を値で返し、I/O は Infrastructure の `EffectRunner` が実行する。
- 状態を **機能ごと（Vertical Slice）** に分ける。タブの中身は enum `TabContent` で表す。
- Presentation は **`ViewModel`** だけを読む。キー入力は **GPUI の Action と `KeyBinding`** にし、部品を子 Entity に分ける。
- 最後に **Cargo workspace** で層をクレートに分ける。
- `.agents/rules/` の現行ルールは、この設計に合わせて変える（[ルールの変更](#ルールの変更)）。

## 背景（レビューの指摘）

| ID | 指摘 | 対応する段階 |
|---|---|---|
| H1 | `ViewerService`（約2,700行、フィールド28個、公開メソッド62個）と `Viewer`（約4,000行、フィールド30個）がそれぞれ一つの構造体。`#[path]` で非公開フィールドに届かせている | 5, 6 |
| H2 | 処理の途中で `backend.*` と `save()`（24か所）を直接呼ぶ。`set_scope → scan → set_scope` のように呼び順に意味がある。テストが呼び出しの記録に頼っている | 4 |
| H3 | `TabState` が `viewing`・`document`・`media`・`favorites_list` のフラグの組み合わせで、あり得ない状態を作れる | 2 |
| H4 | 依存規則を守らせているのが文字列検査だけ。`use crate::{infrastructure::..}` で素通りする | 1（強化）, 7（クレート化） |
| M1 | `BackgroundPort` のメソッドが21個。メディアの同期的な制御も同居している | 4 |
| M2 | Presentation が呼ぶ `service.*` のメソッドが45種類 | 6 |
| M3 | キー割り当てが `on_key_down` の `match key` に直書き | 6 |
| M4 | `generation`・`epoch`・`visit_id`・`preview_id` がすべて `u64`。`browser.epoch = generation` のような代入がある | 1 |
| M5 | エラーが `String`。表示する日本語を Infrastructure と Application が作っている | 1, 6 |
| M6 | `window.ron` の読み書きが `main.rs` に直書き | 1 |
| L1 | お気に入り・指定フォルダ・最近の項目のルールが Application にある | 3 |
| L2 | `execute` が、どのコマンドでも最初に `current_contents()` などを計算する | 5 |
| L3 | 動画フレームが変わるたびに `Vec` を丸ごと複製する | 6 |
| L4 | `poll → execute`、`finish_visit → execute` の再入 | 4 |

## 目標の構成

```mermaid
flowchart LR
  subgraph P["pixhive-presentation"]
    VW["Viewer と子Entity"] --> VM["ViewModel"]
    KB["Action と KeyBinding"] --> CMD["ViewerCommand"]
  end
  subgraph A["pixhive-application"]
    SVC["ViewerService (shell)"] --> MDL["Model::update"]
    MDL --> SL["library / tabs / viewing / media / preview / browsing / navigation / loading"]
    SVC --> VM
  end
  subgraph D["pixhive-domain"]
    DU["DisplayUnit / NavigationHistory / Library"]
  end
  subgraph I["pixhive-infrastructure"]
    RT["Runtime: EffectRunner"] --> CAP["FolderScanner / DecodeQueue / MediaPlayer / PreviewWorker / Dialogs / FileSettingsStore"]
  end
  CMD --> SVC
  SL --> DU
  SVC -- "Vec Effect" --> RT
  RT -- "BackgroundEvent" --> SVC
```

一回の操作の流れ:

```mermaid
sequenceDiagram
  participant V as Viewer
  participant S as ViewerService
  participant M as Model
  participant R as EffectRunner
  V->>S: execute(ViewerCommand)
  S->>M: update(Msg::Command)
  M-->>S: Vec<Effect>（変更があれば最後に Save を1件）
  S->>R: run(effects)
  R-->>V: wake コールバック
  V->>S: poll()
  S->>R: poll()
  R-->>S: Vec<BackgroundEvent>
  S->>M: update(Msg::Event) を1件ずつ
  S-->>V: 採用した ImageResult
  V->>S: view_model()
```

### 完成時のモジュール

```text
crates/pixhive-domain/src/
  image.rs  viewing/  navigation.rs  library.rs
crates/pixhive-application/src/
  lib.rs
  ids.rs          Generation, Epoch, VisitId, PreviewId, OpenId
  error.rs        ViewerError
  effect.rs       Msg, Effect, MediaEffect, Effects（順序付きの積み上げ）
  ports.rs        EffectRunner, BackgroundEvent, MediaSnapshot
  service.rs      ViewerService（shell）
  view_model.rs   ViewModel<'a>
  model/          Model と、複数機能にまたがる処理（open.rs, visit.rs, restore.rs, tests.rs）
  library/        NavExpand、お気に入り・指定フォルダの操作
  tabs/           Tabs, TabState, TabContent, PendingOpen
  browsing/       FolderContents, BrowserState
  navigation/     Navigation, Destination, Visit
  viewing/        ViewerState、画像と書籍の表示
  media/          MediaState、音量、自動再生
  preview/        PreviewState
  loading/        LoadingCoordinator, ImageRequest, DecodedImage
  settings/       AppSettings, SavedTab, サムネイル枠
crates/pixhive-infrastructure/src/
  runtime.rs      Runtime（EffectRunner の実装、各機能へ振り分け）
  background/  filesystem/  imaging/  document/  playback/  persistence/  window_state.rs
crates/pixhive-presentation/src/
  viewer.rs  keymap.rs  image_cache.rs  image_pane.rs  browser.rs  sidebar.rs
  title_bar.rs  seek_bar.rs  volume.rs  menus.rs  layout.rs  theme.rs  window.rs  text.rs
src/main.rs       Composition Root（pixhive バイナリ）
```

## 段階

各段階の完了条件は共通で次のとおり。段階ごとの条件はそれぞれの節に書く。

- `./verify.ps1 -Scope All` が通る。
- 既存のシナリオテストは、名前と確かめる内容を保ったまま通る。書き方を変えたときも、確かめる内容は減らさない。
- 段階の中で変えた `.agents/rules/`、`docs/ARCHITECTURE.md`、`docs/GLOSSARY.md`、`docs/TESTING.md` を同じ変更に含める。用語は実装より先に `GLOSSARY.md` を直す。

### 段階1: ID・エラー・ウィンドウ状態・依存検査の強化

**ID の newtype**（`application/ids.rs`）

```rust
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct Generation(u64);   // 閲覧世代
pub(crate) struct Epoch(u64);        // 一覧世代
pub(crate) struct VisitId(u64);      // 移動要求
pub(crate) struct PreviewId(u64);    // タブプレビュー要求
pub(crate) struct OpenId(u64);       // 背面で開く要求（BackgroundTabs.sequence）
```

- それぞれに `next(self) -> Self` を持たせる。`PreviewId` は今と同じく `wrapping_add`。
- 「タブ切り替えでは一覧世代を閲覧世代に合わせる」は、`Epoch::following(Generation)` という明示的な変換にする。`From` は実装しない。
- `ImageRequest.generation`、`BackgroundEvent` の各フィールド、ポートの引数を置き換える。Infrastructure の `AtomicU64` は内部表現のままにし、境界で `Generation::get()` を使う。

**`ViewerError`**（`application/error.rs`）

```rust
pub(crate) enum ViewerError {
    FolderUnavailable,                 // フォルダを開けません
    LastFolderUnavailable,             // 前回のフォルダを開けません
    FileUnavailable(Option<String>),   // ファイルを開けません（詳細）
    ImageUnreadable,                   // 画像を開けません / 画像を読み込めません
    NoImages,                          // このファイルには画像がありません
    Protected,                         // このファイルは保護されています
    PlaybackUnavailable,               // 再生できません 系
    PlaybackUnsupportedEnvironment,
    AudioUnavailable,
    SeekFailed,
    ExplorerUnavailable(Option<String>),
    ExplorerUnsupportedEnvironment,
    KnownFolderUnavailable,            // Windowsの場所を取得できません
    SettingsLoad(String),
    SettingsSave(String),
}
```

- 列挙子は、今の文言を一つずつ対応させて決める。詳細のメッセージは `Option<String>` に残す。
- 日本語の文言は Presentation の `text.rs` で `ViewerError` から作る。段階1では、中継として `impl Display for ViewerError` を Application に一時的に置いてよい。段階6で `text.rs` へ移し、`Display` は消す。
- `tab_label` の「お気に入り」「一覧」は、段階6で Presentation へ移す。

**`WindowStateStore`**（`infrastructure/window_state.rs`）

- `main.rs` の読み込み・妥当性の検査（有限値、360〜32768、240〜32768）・書き込みを移す。画面内に収まるかの判定は GPUI の `displays()` を使うので、`main.rs` に残す。
- 戻り値は GPUI 非依存の `SavedWindow { x, y, width, height, maximized }`。`file.parent().unwrap()` をやめる。
- 単体テストを足す。壊れた値、範囲外、往復。

**依存検査の強化**（`tests/architecture.rs`、テスト改修・段階Gで完了済み）

- `crate::{ ... }` のまとめた書き方と `super::super::` を展開して、層の名前を判定する（実施済み）。
- 段階7でクレートに分けるまでのつなぎ。

### 段階2: `TabContent` と `Tabs`

```rust
pub(crate) enum TabContent {
    List,
    Favorites,
    Image(ViewerState),
    Document { path: PathBuf, frames: usize, viewer: ViewerState },
    Media { path: PathBuf },
}
pub(crate) struct TabState {
    pub root: Option<PathBuf>,
    pub nav: Navigation,
    pub browser: BrowserState,   // 一覧の選択位置はここ。画像表示中も保持する
    pub content: TabContent,
}
pub(crate) struct Tabs {
    items: Vec<TabState>,        // 表示順。選択中も含める
    active: usize,
    pending: VecDeque<PendingOpen>,
    next_open: OpenId,
}
```

- 対応: `favorites_list` → `Favorites`。`!viewing` → `List`。`viewing` かつ `document` → `Document`。`viewing` かつ `media` → `Media`。それ以外の `viewing` → `Image`。
- `ViewerState.viewing` は消す。`ViewerState` は `Image` と `Document` の中にだけ置く。`ViewerState::navigate` の一覧側の分岐（端で止まる）は `BrowserState` へ移す。
- `tab_kind`、`view_count`、`showing_image`、`viewing_media`、`image()` は `match self.content` 一つで書く。
- `Tabs::active() / active_mut() / get(i) / iter()` を用意し、`i - usize::from(i > active)` の添字計算をなくす。
- タブ切り替え時の走査結果の引き継ぎ（`swap_tab` の contents・covers・branches の移し替え）は、`Tabs::select` の中で今と同じ規則のまま行う。共有キャッシュにする話は [TABS.md](TABS.md) で別に扱う。
- 段階2では `ViewerService` の公開 API の形を保つ。Presentation の `state().viewing` は `is_viewing()` に置き換える。
- 完了条件: `TabState` を作れる場所が、`TabContent` を通る経路だけになっている。

### 段階3: `Library` を Domain へ

```rust
// domain/library.rs
pub(crate) struct Library { favorites: Vec<PathBuf>, opened: Vec<PathBuf>, recent: Vec<PathBuf> }
impl Library {
    pub fn add_favorite(&mut self, path: PathBuf) -> bool;
    pub fn remove_favorite(&mut self, path: &Path) -> bool;
    pub fn register_opened(&mut self, path: PathBuf);
    pub fn remove_opened(&mut self, path: &Path) -> bool;
    pub fn align_opened(&mut self, requested: &Path, canonical: &Path);
    pub fn remember_recent(&mut self, path: PathBuf);          // 新しい順、最大10件
    pub fn favorite_origin(&self, path: &Path) -> Option<&Path>; // 最も深い起点
    pub fn opened_origin(&self, path: &Path) -> Option<&Path>;
    pub fn root_for(&self, current_root: Option<&Path>, path: &Path) -> Option<PathBuf>;
    pub fn can_explore(&self, current_root: Option<&Path>, path: &Path) -> bool;
}
```

- `NavGroup` と `NavExpand`（画面の開閉状態）は Application に残す。`origin_in(group, path)` は、Library の2つのメソッドを振り分けるだけにする。
- `list_nav` の判定も、純粋な関数として `domain/navigation.rs` へ移す。
- テストは `service.rs` の該当シナリオから、Domain の単体テストへ移す。シナリオ側には、組み合わせの確認だけを残す。

### 段階4: Effect の導入（TEA の核）

**型**（`application/effect.rs`）

```rust
pub(crate) enum Msg { Command(ViewerCommand), Event(BackgroundEvent) }

pub(crate) enum Effect {
    Visit { id: VisitId, destination: Destination },
    /// 選択中タブの文脈を一度に切り替える。順序つきで、以降のデコード・再生はこの起点で検証する。
    Activate { generation: Generation, scope: PathBuf },
    ScanFolder { epoch: Epoch, scope: PathBuf, path: PathBuf },
    ScanCover  { epoch: Epoch, scope: PathBuf, path: PathBuf },
    ScanTree   { epoch: Epoch, scope: PathBuf, path: PathBuf },
    ReadMetadata { generation: Generation, images: ImageList },
    ReadFrames { generation: Generation, scope: PathBuf, path: PathBuf },
    ReplaceImages { display: Vec<ImageRequest>, prefetch: Vec<ImageRequest> },
    TabPreview(Option<TabPreviewRequest>),
    Media(MediaEffect),
    OpenInExplorer { scope: PathBuf, path: PathBuf },
    PickFolder,
    Save(AppSettings),
}
pub(crate) enum MediaEffect {
    Open { generation: Generation, path: PathBuf }, Play, Pause, Seek(f64), Stop, SetVolume(f32),
}
```

- `set_scope` と `set_generation` はなくす。走査は起点を値で持つ。デコードと再生は直前の `Activate` の起点を使う。今の `activate()` で行っている `set_generation`・`replace_images(空)`・`stop_media`・`set_scope` は、`Activate` 1件にまとめる。
- 今の `request_cover`・`ensure_tree` の「起点を一時的に差し替えて戻す」書き方は、`ScanCover`・`ScanTree` の `scope` に置き換える。

**ポート**（`application/ports.rs`）

```rust
pub(crate) trait EffectRunner {
    fn run(&mut self, effects: Vec<Effect>);
    fn poll(&mut self) -> Vec<BackgroundEvent>;
}
```

- `BackgroundPort` と `SettingsStore`（Application から見たもの）は消す。設定の読み込みは Composition Root が `FileSettingsStore::load` で行い、`ViewerService::new(runner, Result<AppSettings, ViewerError>)` へ渡す。
- `media_snapshot()` の同期問い合わせはやめる。`Runtime::poll` が、前回と違うときだけ `BackgroundEvent::Media(MediaSnapshot)` を出す。比べるのは `generation`・`frame_id`・`position`・`playing`・`ready`・`error`・`volume`。
- 保存の失敗は `BackgroundEvent::SaveFailed(ViewerError)` で返す。
- Infrastructure の中は能力ごとに分けてよい: `FolderScanner`、`DecodeQueue`（今の Queue とワーカー）、`MediaPlayer`、`PreviewWorker`、`Dialogs`、`FileSettingsStore`。`Runtime` が `Effect` を振り分ける。

**`ViewerService` を shell にする**

```rust
pub(crate) struct ViewerService { model: Model, runner: Box<dyn EffectRunner> }
impl ViewerService {
    pub fn execute(&mut self, command: ViewerCommand) {
        let effects = self.model.update(Msg::Command(command));
        self.runner.run(effects);
    }
    pub fn poll(&mut self) -> Vec<ImageResult> { /* Image は model.accepts で選び、他は update へ */ }
    pub fn view_model(&self) -> ViewModel<'_>; // 段階6
}
```

- `Model` の中では、`Effects`（`Vec<Effect>` の薄いラッパー）に積むだけにする。ポートは呼ばない。
- Model の中で別の操作を呼ぶこと（今の `Picked → OpenRoot`、`finish_visit → Navigate`）は、純粋な関数呼び出しなので許す。Effect は積まれた順に実行されるので、今の呼び順が保たれる。
- 保存は `dirty` フラグにする。`update` の最後に、`dirty && restoring.is_none()` のときだけ `Effect::Save` を1件積む。24か所の `self.save()` は `self.mark_dirty()` に置き換える。
- 画面からデータを求める呼び出し（`ensure_folder`、`ensure_tree`、`request_cover`、`request_images`、`update_tab_preview`、`remember_offset`）も `ViewerCommand::Load(LoadCommand::..)` として `update` を通す。結果として出る `Effect` は今の呼び出しと同じにする。

**移行の手順**

1. `Effects` を作り、`self.backend.x(..)` を `self.effects.push(Effect::X{..})` に置き換える。公開の入口が終わるときに、まとめて `BackgroundPort` へ流す（中継の層）。テストが通ることを確かめる。
2. `Runtime: EffectRunner` を実装し、中継の層と `BackgroundPort` を消す。
3. `harness.rs` の `FakeBackend` を `FakeRunner` に置き換える。`FakeRunner` は受け取った `Vec<Effect>` を記録し、テストから `BackgroundEvent` を送れるようにする。シナリオテストは `assert!(effects.contains(&Effect::ScanTree { .. }))` の形で、要求の値を確かめる。

- 完了条件: Application の中に、ポートのメソッドを直接呼ぶ箇所がない。`Effect` は `PartialEq` と `Debug` を実装し、テストで比べられる。

### 段階5: 機能ごとの状態分割

```rust
pub(crate) struct Model {
    library: Library,            // 段階3
    nav_expand: NavExpand,
    tree: TreeCache,             // nav_branches, nav_pending
    tabs: Tabs,                  // 段階2
    settings: ViewSettings,      // display_mode, thumbnail_edge
    media: MediaState,           // snapshot, volume, volume_before_mute, autoplay, request
    preview: PreviewState,       // id, request, result
    loading: LoadingCoordinator, // posted も含める
    modal: Option<Modal>,        // Modal::PickingFolder
    restoring: Option<Restore>,
    error: Option<ViewerError>,
    dirty: bool,
}
pub(crate) enum ViewerCommand {
    Library(LibraryCommand), Tab(TabCommand), Navigate(Step), View(ViewCommand),
    Media(MediaCommand), Load(LoadCommand), PickFolder,
}
```

- 機能のモジュール（`library/`、`tabs/`、`viewing/`、`media/`、`preview/`、`browsing/`、`navigation/`、`loading/`）は互いを参照しない。それぞれ `fn update(&mut self, cmd, fx: &mut Effects)` と、問い合わせのメソッドを持つ。
- 複数の機能にまたがる処理は `model/` に置く。フォルダを開く（Library＋Tabs＋Loading）、訪問結果の採用、タブ切り替え、復元。
- `picking` の確認は `Model::update` の入口で一度だけ行う。どのコマンドが選択中でも通るかは、`Modal::allows(&ViewerCommand)` の表にする。**表を作る前に、今の挙動（32か所のガード）をそのまま固めるテストを書く。**
- `execute` の前に毎回行っている計算（`current_contents`、`view_count`、`item_count`）は、必要な分岐の中だけで行う。
- `#[path]` の子モジュールはなくす。各機能のフィールドは `pub(super)` か、その機能のメソッドで公開する。
- 完了条件: `service.rs` は shell だけで、200行以下を目安にする。`model/mod.rs` の `update` は振り分けだけ。

### 段階6: Presentation（ViewModel・Action・子 Entity）

**`ViewModel<'a>`**（`application/view_model.rs`）

- `ViewerService::view_model()` が `Model` を借りた読み取り専用の窓を返す。`render` の最初に1回作る。
- 中身は、タブ列（`TabKind`・パス・進み具合）、選択中タブの `TabContent` の要約、表示モード、サムネイル枠、ナビの開閉と行の問い合わせ（`tree_folders`、`cover_image`、`is_expanded` など）、シーク情報、`MediaSnapshot`、`Option<&ViewerError>`、モーダル。
- 文字列は作らない。表示名、エラーの文言、「お気に入り」「一覧」は `presentation/text.rs` で作る。
- 完了条件: Presentation が `ViewerService` で使うのは `execute`、`poll`、`view_model`、要求を作る関数（`request`、`request_frame`）だけ。

**Action と `KeyBinding`**（`presentation/keymap.rs`）

- `actions!(pixhive, [Next, Previous, ShowList, ToggleFullscreen, TogglePlayback, CloseTab, NextTab, PreviousTab, ...])` を定義する。今の `on_key_down` の割り当てを、キーコンテキスト付きの表にする。
- キーコンテキストは `Viewer`（共通）、`List`、`Viewing`、`Media`、`Fullscreen`、`Menu`。`render` でその時の状態から付ける。
- 見開き（右→左）で左右を逆にする処理は、Action の処理側で `image_pane::horizontal_command` を通す。キー表には持たせない。
- 押し続けを無視する処理（Space、F の `is_held`）と、全画面で修飾キーを無視する処理が、Action でも同じように動くことを最初に確かめる。足りなければ、その2つだけ `on_key_down` に残す。
- マウス、ホイール、ドラッグはリスナーのままにする。

**子 Entity**

- `Sidebar`、`TitleBar`（タブのドラッグ・ホバー・プレビュー）、`Browser`、`ImagePane`、`SeekBar`、`VolumePopup` を `Entity` にし、ホバー、ドラッグ、ホイールの積算を各自で持つ。
- 子から `Viewer` へは `EventEmitter` で `ViewerCommand` を送る。`Viewer` だけが `ViewerService` を持つ。
- `ImageCache` は `Entity<ImageCache>` として一つだけ作り、一覧・画像ペイン・シークバーのプレビューで共有する（マップは分けない）。`poll` は `Viewer::render` の最初のままにする。
- 動画フレーム（L3）は、`Runtime` が新しいフレームの `Vec<u8>` を1回だけ渡す形にする（`BackgroundEvent::MediaFrame { generation, frame_id, size, bgra }`）。複製せずに `RenderImage` にする。
- 完了条件: `Viewer` のフィールドは、子 Entity・`ViewerService`・フォーカス・メニュー・ナビ幅程度になる。実画面で[代表シナリオ](../TESTING.md#実画面に残す代表シナリオ)と、全キー割り当て、全画面、タブのドラッグ、ホイールを確認する。

### 段階7: Cargo workspace

```toml
# Cargo.toml（ルート）
[workspace]
members = ["crates/*"]
resolver = "3"
[workspace.dependencies]   # gpui, image など、版をここで揃える
[package]
name = "pixhive"           # バイナリ。src/main.rs、build.rs、assets/ はここに残す
[profile.release]          # 今の設定をそのまま残す
```

| クレート | 依存してよいもの |
|---|---|
| `pixhive-domain` | std だけ |
| `pixhive-application` | domain |
| `pixhive-infrastructure` | application、domain、画像・PDF・zip・rfd・windows・ron・serde |
| `pixhive-presentation` | application、domain、gpui、image（`RenderImage` 用）、async-channel |
| `pixhive`（bin） | すべて、gpui_platform |

- 順番: domain → application → infrastructure → presentation の順に、1クレートずつ切り出す。
- 各クレートの `lib.rs` で公開する型を絞る。ほかの層から使う型だけを `pub` にする。
- `tests/architecture.rs` は、各クレートの `Cargo.toml` の依存表が上の表に合うかの検査に変える。Domain と Application で `std::fs`、`std::thread` を使わないことの文字列検査は残す。
- スクリプトの変更:
  - `verify.ps1`: `--bin pixhive` を `--workspace` にする。`Presentation` の範囲は `-p pixhive-presentation`、`Infrastructure` の範囲は `-p pixhive-infrastructure -p pixhive-application` にする。Clippy は `--workspace`。
  - `scripts/verification-plan.ps1`: `^src/presentation/` を `^crates/pixhive-presentation/`、`^src/infrastructure/` を `^crates/pixhive-infrastructure/` にする。
  - `scripts/test-verification-plan.ps1`: 10ケースのパスを新しい配置に直す。
  - `scripts/write-third-party-licenses.ps1`: `cargo tree` と `cargo metadata` の結果から、ワークスペース内のクレート（`pixhive-*`）を除く。
  - `build.ps1`、`scripts/package-release.ps1`、`.github/workflows/release.yml`: 出力先が `target/release/pixhive.exe` のままであることを確かめる。
- 完了条件: 層をまたぐ不正な `use` がコンパイルエラーになる。`verify.ps1 -Scope All` と配布用 EXE のビルドが通り、`THIRD_PARTY_LICENSES.txt` に差分がない。

## ルールの変更

各段階で、関係するルールを同じ変更の中で書き換える。完成時の内容は次のとおり。

### `.agents/rules/application.md`

- 閲覧状態を変える入口は `ViewerCommand`。`Model::update` は状態を変えて `Effect` を積むだけにする。ポートを直接呼ばない。
- 起点などの文脈は `Effect` の値に入れる。呼び順に意味を持たせない。
- 機能のモジュールは互いを参照しない。複数の機能にまたがる処理は `model/` に置く。
- 保存は `mark_dirty()` で行う。`Effect::Save` は1回の `update` で最大1件。
- 表示する文言を作らない。エラーは `ViewerError`。
- `std::fs`、`std::thread`、`gpui`、`rfd`、`image::ImageReader`、Infrastructure と Presentation を書かない（現行どおり）。
- `ImageCache` は Presentation の型（現行どおり）。
- **削除**: 「`BackgroundPort` は一つに保つ」「`#[path]` の子モジュールにする」とその例。

### `.agents/rules/domain.md`

- 扱う範囲に「お気に入り・指定フォルダ・最近開いたフォルダの並びと起点の選び方（`Library`）」を足す。

### `.agents/rules/infrastructure.md`

- `EffectRunner`（`Runtime`）と `FileSettingsStore`、`WindowStateStore` を実装する。中は能力ごとに分けてよい。
- エラーは `ViewerError` で返す。日本語の文言を作らない。
- メディアの状態は、変わったときだけ `BackgroundEvent` で返す。
- 結果の採否を決めない、GPUI を持たない、サムネイルをディスクに保存しない（現行どおり）。

### `.agents/rules/presentation.md`

- Application から読むのは `ViewModel` だけ。操作は `ViewerCommand` で送る。
- キー入力は `keymap.rs` の Action と `KeyBinding` で定義する。`on_key_down` に割り当てを足さない。
- 部品は子 Entity にし、`ViewerService` を持つのは `Viewer` だけ。
- 表示する文言とエラーの文言は `text.rs` で作る。
- `ImageCache` は `Entity<ImageCache>` 一つ。完了の回収は `Viewer::render` の `poll`（現行どおり）。

### `.agents/rules/rust.md`

- 命名: タブ列は `Tabs`、選択中は `Tabs::active()`、タブの中身は `TabContent`。`BackgroundTabs`、`ViewerService.tab` は使わない。
- 閲覧世代、一覧世代、各要求の ID は newtype を使い、`u64` のまま受け渡ししない。
- テスト: 機能の単体テストは実装の隣に置く。複数の機能にまたがるシナリオは `model/tests.rs`。Application のテストは `Effect` と `BackgroundEvent` の値で確かめる。

### その他

- `tests/architecture.rs`: 段階1で強化し、段階7で依存表の検査に変える。
- `.agents/skills/pixhive-verify/SKILL.md`、`docs/TESTING.md`: 段階7で、範囲指定とパスを新しい配置に直す。
- `docs/ARCHITECTURE.md`: 各段階で、該当する節を書き換える。完成時は、この文書の「目標の構成」と「段階」の内容を現行設計として移す。

## 用語の変更（`docs/GLOSSARY.md`）

| 日本語 | コード上の名称 | 定義 | 段階 |
|---|---|---|---|
| 閲覧世代 | `Generation` | 既存の `generation` を型にする | 1 |
| 一覧世代 | `Epoch` | 既存の `epoch` を型にする | 1 |
| 移動要求ID | `VisitId` | 最新の移動要求だけを採用するための番号 | 1 |
| プレビュー要求ID | `PreviewId` | 最新のタブプレビュー要求だけを採用するための番号 | 1 |
| 背面で開く要求ID | `OpenId` | 背面タブのフォルダ取得を区別する番号 | 1 |
| エラー | `ViewerError` | 画面に出す失敗の種類。文言は Presentation が決める | 1 |
| ウィンドウ状態 | `WindowStateStore` / `SavedWindow` | `window.ron` の読み書きと値 | 1 |
| タブの中身 | `TabContent` | 一覧、お気に入り一覧、画像、書籍、動画・音声のどれを前面にしているか | 2 |
| タブ列 | `Tabs` | 表示順の閲覧タブと選択中タブの位置、背面で開く待ち行列 | 2 |
| ライブラリ | `Library` | お気に入り、指定フォルダ、最近開いたフォルダ | 3 |
| メッセージ | `Msg` | 操作（`ViewerCommand`）または完了通知（`BackgroundEvent`） | 4 |
| 副作用要求 | `Effect` | Application が Infrastructure に頼む処理を表す値 | 4 |
| 副作用の実行器 | `EffectRunner` | `Effect` を実行し、完了通知を返すポート | 4 |
| 閲覧モデル | `Model` | Application の状態全体。`update` で変える | 4 |
| 操作待ち | `Modal` | フォルダ選択中など、他の操作を止めている状態 | 5 |
| 画面用の値 | `ViewModel` | Presentation が読む、読み取り専用の窓 | 6 |

- 削除・置き換え: `ViewerService.tab`（→ `Tabs::active()`）、`BackgroundTabs`（→ `Tabs`）、`ViewerState.viewing`（→ `TabContent`）。「背面のタブ」は、`Tabs` の中で選択中以外のタブを指す語として残す。
- 命名規則の「タブは `TabState`、選択中は `tab`、背面は `BackgroundTabs`」を、上の名前に直す。
- `Model` と `ViewModel` を、閲覧状態（`ViewerState`）と混同しない、という一文を足す。

## 注意点

- **動作を変えない。** 各段階の最初に、変える範囲の挙動を固めるテストが足りているかを確かめ、足りなければ先に書く。とくに段階4（Effect の順序）と段階5（`picking` の許可表）。
- **Effect の順序。** 今は処理の途中で非同期の要求を出しているので、まとめて最後に出しても外から見た違いはない。ただし `Activate` を、同じ `update` の中の `ScanFolder` などより前に積むこと。
- **保存の回数。** 今の `FileSettingsStore` は連続した保存を1回にまとめているので、`Save` が1回の `update` で最大1件になっても書き込みの回数は増えない。
- **性能。** `ViewModel` は借用にして、描画ごとの複製を増やさない。`Effect::ReplaceImages` は、今の `posted` と同じ内容なら積まない。
- **Action の差。** GPUI の Action では押し続けの判定ができない可能性がある。段階6の最初に試作して確かめる。
- **クレート化と `pub`。** 段階7では、公開範囲が広がりすぎないよう、各クレートの `lib.rs` で再公開する型を一覧にしてから移す。

## 実装中に決めること

- `ViewModel` で、ナビの行のように数が多い問い合わせを、メソッドで残すか、描画範囲の分だけ値にするか。
- `ViewerError` の列挙子の細かさ（`PlaybackUnavailable` の分け方など）。
- `Modal` に、フォルダ選択のほかに入れるもの（メニュー表示中は Presentation の状態なので入れない想定）。
