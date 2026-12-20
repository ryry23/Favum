# テスト改修設計

[計画一覧・状態](README.md) · [アーキテクチャ改修設計](ARCH_REFACTOR.md) · [検証](../TESTING.md) · [用語](../GLOSSARY.md)

2026-12-20 合意。[ARCH_REFACTOR.md](ARCH_REFACTOR.md) の前に行う。製品コードの操作・保存形式は変えない。テストと、テストを支える最小限のテスト用コードだけを変える。仕様（`docs/SPEC.md` 配下）は触らない。

## 目的

- 構造を変えても動作が変わっていないことを、外から見える結果で検出できるようにする。
- 現行の挙動を、改修前に固定する（特性テスト）。
- 実装の呼び方に結びついたテストを、値で確かめる形へ寄せる。

## 方針

1. **挙動を変えない。** 失敗するテストが見つかったら、挙動を直さず、現行の挙動に合わせてテストを書く。製品のバグらしきものは `docs/plans/` に記録するだけにする。
2. **確かめる内容を減らさない。** 既存テストの統合・分割で、確認項目を落とさない。
3. **足すものは三つに絞る。** (a) 改修で壊れやすい箇所の固定、(b) 表駆動の網羅、(c) 層の境界の検査。それ以外は足さない。
4. **新しいテスト用依存は足さない**（[TESTING.md](../TESTING.md)）。
5. 各段階は単独でマージできる。完了条件は共通で `./verify.ps1 -Scope All` が通ること。

## レビューの結果

| ID | 指摘 | 対応 |
|---|---|---|
| T1 | `picking` 中にどのコマンドが通るかを固めるテストがない（ARCH 段階5の前提） | 段階A |
| T2 | ポート呼び出しの順序と保存回数を確かめていない。`FakeIo` が種類ごとに別フィールドへ記録する（ARCH 段階4の前提） | 段階B |
| T3 | エラー文言の対応を確かめていない（ARCH 段階1の前提） | 段階C |
| T4 | タブの種類ごとの操作の表がない（ARCH 段階2の前提） | 段階D |
| T5 | `window.ron` の読み書きにテストがない（ARCH 段階1） | 段階E |
| T6 | キー割り当てにテストがない（ARCH 段階6の前提） | 段階F |
| T7 | `tests/architecture.rs` が文字列検査のみ。`crate::{..}` と `super::super::` を通す。使っていない名前が残る | 段階G |
| T8 | 70行級のシナリオに関心が混在している。クリックの規則を似た形で繰り返している | 段階H |
| T9 | 実環境に依存するテストがあるか未確認（`explorer_opens_a_folder_and_selects_a_file`） | 段階H |

## 共通の道具

### `FakeIo` に呼び出しの時系列を足す（段階B）

`viewing/harness.rs` の `FakeBackend` が、ポートが呼ばれるたびに時系列の記録へ追加する。既存のフィールド（`scans`、`metadata_requests` など）は残し、既存テストは変えない。

```rust
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Call {
    Visit(u64),
    SetScope(PathBuf),
    SetGeneration(u64),
    ScanFolder(u64, PathBuf),
    ScanCover(u64, PathBuf),
    ScanTree(u64, PathBuf),
    ReadMetadata(u64),
    ReadFrames(u64, PathBuf),
    ReplaceImages { display: usize, prefetch: usize },
    TabPreview(bool),
    OpenMedia(u64, PathBuf),
    PlayMedia, PauseMedia, SeekMedia(f64), StopMedia, SetVolume(f32),
    OpenInExplorer(PathBuf),
    PickFolder,
    Save,   // FakeStore が同じ記録へ追加する
}
// FakeIo.calls: Vec<Call>
// FakeIo::take_calls(&mut self) -> Vec<Call>
```

- `FakeStore` も `Save` を同じ列へ追加する（`Rc<RefCell<FakeIo>>` を共有させる）。
- ARCH 段階4で `Effect` へ置き換えるとき、`Call` の列はそのまま `Effect` の列に対応づけられる。**段階4の完了時、この記録で書いたテストは `Effect` の値の比較へ書き換える。確かめる内容は変えない。**
- 数値の ID は現状 `u64`。ARCH 段階1の newtype 化の際に型だけ直す。

### 表駆動の書き方

- 表は `const` か関数内の配列で、「状況・操作・期待」を1行にする。
- 失敗したときに、どの行かが分かるよう `assert!(.., "{case}")` に名前を入れる。
- `ViewerCommand` を網羅する検査は、`match` を網羅的に書き、`_ =>` を使わない。コマンドを足すと、コンパイルが通らなくなって表の更新を促す。

## 段階

### 段階A: `picking` の許可表（T1）

`picking`（フォルダ選択ダイアログ中）の挙動を固定する。場所は `viewing/tests.rs`。

- `ViewerCommand` の全バリアントについて、`picking` 中に実行したとき、(1) 状態が変わらない、(2) ポート呼び出し（`Call`）が増えない、(3) 保存が増えない、を確かめる。ただし、現行で通るコマンドは「通る」と表に書く。**表は現行の `service.rs` のガードを読んで作る。** 推測で書かない。
- `Picked(Some)`、`Picked(None)` の完了通知も、`picking` が解除されることと、その後のコマンドが通ることを確かめる。
- 完了条件: ARCH 段階5の `Modal::allows` の表と同じ分類が、このテストの表から機械的に作れる。

### 段階B: 呼び出しの順序と保存回数（T2）

先に「共通の道具」の `Call` 記録を入れる。そのうえで、次の操作の `Call` 列を固定する。場所は `viewing/tests.rs`（まとめて `mod ordering`）。

| 操作 | 確かめること |
|---|---|
| `OpenRoot` → 訪問完了 | `Visit` の後に、`SetGeneration`・`StopMedia`・`SetScope` が `ScanFolder` より前。`ReplaceImages(空)` を含む |
| `OpenItem`（画像） | 新しいタブの `SetGeneration` が `ReplaceImages` より前 |
| `OpenItem`（動画） | `StopMedia` の後に `OpenMedia`。再生は開始しない |
| `SelectTab` | 走査結果の引き継ぎで、余計な `ScanFolder` を出さない |
| `SetDisplayMode` | 同じモードなら何も出ない。違うなら `ReadMetadata` を出し、`Save` が1件 |
| `Navigate(Back/Up)` | 履歴の移動で `Visit` を1件。保存は1件 |
| `ensure_tree`、`request_cover` | 走査の `scope` が呼び出し前後で変わらない（`SetScope` が往復する） |
| 設定の変更（`SetVolume`、`SetThumbnailEdge`、`ToggleBranch`） | `Save` が1件。値が変わらないときは0件 |
| `PickFolder` → `Picked` | `PickFolder` が1件。`Save` は選択後に1件 |

- 保存回数の確認は、`>=` ではなく `==` で書く。既存の `saved.borrow().writes >= 4`（`mode_survives_folder_changes_and_restart`）は残したまま、新しい表で厳密にする。
- 「1回の操作で `Save` が最大1件」（ARCH 段階4で守らせる性質）が、現行で成り立たない操作が見つかった場合は、**現行の件数をそのまま書き**、コメントで ARCH 段階4で1件にまとまることを記す。
- 完了条件: ARCH の「注意点」の「Effect の順序」「保存の回数」が、このテストで確認できる。

### 段階C: エラーの対応表（T3）

現行の文言を `Option<String>` の `error` の値で固定する。場所は `viewing/tests.rs`。

| 原因 | 注入する方法 | 期待する文言 |
|---|---|---|
| フォルダを開けない | `Visited { result: Err }` | 現行のメッセージ |
| 前回のフォルダを開けない | 復元時の `Err` | 同上 |
| 書籍に画像がない | `read_frames` 結果が空 | 「このファイルには画像がありません」 |
| 画像を読めない | `Image` の `Err` | 現行の文言 |
| 保存失敗 | `FakeStore::save` が `Err` | 現行の文言 |

- `FakeStore` に `fail_next_save: bool` を足す。
- 文言は、実装から**コピーせず、現行の出力を読んで書く**。表の内容は ARCH の `ViewerError` の列挙子との対応表（ARCH 段階1）を作る材料にする。
- 完了条件: ARCH `ViewerError` の15列挙子のうち、Application から出るものすべてに、対応するテストの行がある（Infrastructure から出る分は段階Hで足す）。

### 段階D: タブの種類ごとの操作表（T4）

`TabKind`（一覧、お気に入り、画像、書籍、動画・音声）ごとに、同じ操作の結果を表にする。場所は `viewing/tabs.rs`。

- 操作: `Next`、`Previous`、`Up`、`Back`、`Seek`、`ShowList`、`OpenItem`、`SelectTab`、`CloseTab`、`ToggleFullscreen` 相当の `view` 状態の変更。
- 期待: 結果の `tab_kind`、`state().viewing`、`selected`、`list_selection`、`tab_count`、`can_navigate`。
- 書籍・動画は、画像の送り順に入らないこと、一覧へ戻る履歴の扱い（TESTING.md の代表シナリオ2、5）を含める。
- 完了条件: ARCH 段階2の `TabContent` の5種類すべてが表の行に出る。

### 段階E: `window.ron` の読み書き（T5）

ARCH 段階1の `WindowStateStore` を切り出す**前**に、現行の `main.rs` の振る舞いを固定するのは難しい（GPUI 依存の関数に埋まっている）。ここでは**切り出しと同時**に単体テストを書く。

- この段階は ARCH 段階1の中で行い、本書では、必要なテストの一覧だけ決める。
- 一覧: 往復、壊れた値、非有限値（NaN、無限大）、範囲外（幅360未満、32768超、高さ240未満、32768超）、ファイルなし、親フォルダなしのパス、最大化フラグ。
- ここで書いたテストは、ARCH 段階1の完了条件に含まれる。

### 段階F: キー割り当ての表（T6）

`on_key_down` に直書きされた割り当てを、**挙動を変えずに** `Key + 状態 → Option<ViewerCommand 相当>` の純粋な関数へ切り出し、テストする。

- 切り出し先: `presentation/keymap.rs`（新規。ARCH 段階6で `Action` と `KeyBinding` に置き換えるとき、この関数とテストが対応表になる）。
- 入力: キー名、修飾キーの有無、押し続け、`viewing`・全画面・メニュー・書籍・動画の状態、見開きの向き。
- 出力: 実行するコマンド、または無視。
- 確かめる内容: 全キー（左右上下、Space、F、Esc、Home/End、数字や PageUp/PageDown など現行にあるもの）、全画面で修飾キーを無視、押し続けの無視（Space、F）、右→左で左右反転、メニュー表示中は無視、一覧／画像／動画での違い。
- **これは製品コードを動かす変更**。実画面で全キー割り当てを確認する（[TESTING.md](../TESTING.md) の代表シナリオ）。
- 完了条件: `on_key_down` の `match key` が、関数の呼び出しだけになる。表のキー数と、旧実装のキー数が一致する。

### 段階G: 依存検査の強化（T7）

`tests/architecture.rs` を強化する。ARCH 段階1の「依存検査の強化」と**同じ内容**なので、本書が先に実施し、ARCH 側は完了済みにする。

- `crate::{ a::.., b::.. }` を展開して、先頭の層名を判定する。
- `super::super::` を、現在のモジュールの絶対パスへ解決して判定する。
- `use` 以外の `crate::infrastructure::...` の直接参照も検出する（現行の `contains` の動作を保つ）。
- 使っていない `eframe::`、`egui::` の項目は、現行の `Cargo.toml` に依存がないことを確認して消す。
- 検査用の自己テストを足す: 違反する短い文字列を与え、検出されること（検出器自体の単体テスト）。依存は足さず、`sources` と判定を関数に分ける。
- 完了条件: 検査器の自己テストが、素通りしていた書き方（`use crate::{infrastructure::x};`、`use super::super::infrastructure::x;`）を検出する。

### 段階H: 整理（T8・T9）

**重複・肥大の整理**（確かめる内容は減らさない）

- `favorites_stay_separate_from_opened_folders`（約70行）と `only_the_folder_menu_adds_a_designated_folder`（約70行）を、関心ごとに分ける。タブ数・選択、ツリー展開、保存と復元、起点の選び方。
- `left_click_*`、`tree_click_*`、`different_group_*`、`registered_folder_adopts_*`、`nav_click_adopts_*` は、「クリックの種類・現在のタブの状態・期待するタブ」の表にまとめられるものだけまとめる。まとめるのは、同じ初期状態から始まるものに限る。
- 作業は、**分割・統合の前後で `cargo test -- --list` の名前と件数の差分を記録**し、確認項目が減っていないことを人が確かめる。

**環境依存（T9）**

- `explorer_opens_a_folder_and_selects_a_file` の中身を確認する。実際に Explorer を起動するなら、引数の組み立てを関数に切り出して、その関数をテストする形にする。すでに引数の組み立てだけなら、何もしない。
- `playback` の `video_frames_wait_until_their_timestamp` など時間に依存するものが、待ち時間で不安定になっていないかを確認する。不安定なら、時計を引数で渡す形にする。

**Infrastructure のエラー**

- ARCH `ViewerError` のうち、Infrastructure から出るもの（再生、音声、シーク、Explorer、既知のフォルダ、設定の読み込み）が、現行でどんな文言になるかを、既存テストの範囲で確かめる。足りないものは、文言を確かめるテストを足す。

## 実施順と依存

```mermaid
flowchart LR
  G["G 依存検査"] --> B
  B["B 呼び出し順序・保存回数"] --> A["A picking の許可表"]
  B --> C["C エラー文言"]
  C --> D["D タブ種類ごとの表"]
  D --> F["F キー割り当て"]
  F --> H["H 整理"]
  E["E window.ron（ARCH 段階1で実施）"]
```

- G と B を先に行う。B の記録の仕組みが、A と C の基礎になる。
- F は製品コードに触れるので、実画面の確認が要る。他の段階はテストのみ。
- H は最後に行う。先に整理すると、足したテストとの差分が追いにくくなる。
- E は ARCH 段階1の中で実施する。

## ARCH_REFACTOR.md との対応

| ARCH の段階 | 前提となる本書の段階 |
|---|---|
| 段階1 | C、E（本書の中で実施）、G |
| 段階2 | D |
| 段階3 | H の `favorites` 分割 |
| 段階4 | B |
| 段階5 | A、B |
| 段階6 | F |
| 段階7 | G（クレート化で検査が表の検査へ置き換わる） |

## 完了条件

- 本書の段階A〜D、F〜Hが完了し、`./verify.ps1 -Scope All` が通る。
- 追加したテストを、現行コードで実行して**すべて通る**。
- 追加したテストの一部を、意図的に壊した実装（例: `Activate` 相当の呼び順の入れ替え、`picking` ガードの削除、保存の二重呼び出し）で**失敗する**ことを、手元で一度確かめる。確かめた内容と結果は、会話に書く。コミットには含めない。
- `docs/TESTING.md` の「画面なしで検証するもの」に、`Call` の時系列記録、表駆動、依存検査の自己テストを書き足す。
- `docs/GLOSSARY.md` に用語を足すときは、実装より先に直す。本書で新しい用語は作らない（`Call` はテスト内の型で、用語ではない）。

## 実装中に決めること

- 段階Bで、`Call` の記録を `FakeBackend` に持たせるか、`FakeIo` に持たせるか（`FakeStore` からも書くため、`FakeIo` が自然）。
- 段階Fの切り出し関数の入力をどこまで細かくするか（キー、修飾、状態の組み合わせ）。
- 段階Hで、クリックの表にまとめる範囲。
