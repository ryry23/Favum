# バグ管理表

最終更新：2026-12-22。2026-12-21 のコード監査分（B-14〜B-52）に対する再監査と、新規監査（B-53〜B-69）の結果を統合したもの。後続の修正作業では「未対応・不完全」の表を上から（または難易度・関連ファイルごとにまとめて）対応する。

## サマリー

| 重要度 | 件数 | 難易度: 小 | 難易度: 中 | 難易度: 大 |
| --- | ---: | ---: | ---: | ---: |
| 高 | 0 | 0 | 0 | 0 |
| 中 | 10 | 8 | 2 | 0 |
| 低 | 20 | 20 | 0 | 0 |
| 合計 | 30 | 28 | 2 | 0 |

## 未対応・不完全（後続対応対象）

### 中

| ID | 状態 | 難易度 | 対象 | 現象・影響 | 原因 | やること・テスト |
| --- | --- | --- | --- | --- | --- | --- |
| B-14 | 不完全 | 小 | `crates/pixhive-infrastructure/src/persistence/mod.rs` (L134-L136, L152-L166, L202-L218) | ディスク満杯や権限エラー等で設定保存が失敗しても UI に `SaveFailed` が通知されない。失敗時に `app-settings.<pid>.ron.tmp` が残る。 | `FileSettingsStore::save` はキュー投入のみで `Ok(())` を返し、書込スレッドの `write_file` エラーが `eprintln!` で握りつぶされている（1000ms デバウンスは修正済）。 | 書込失敗を共有スロットやコールバックで `Runtime::poll` 経由の `BackgroundEvent::SaveFailed(ViewerError::SettingsSave(...))` として返す。`write_all` / `sync_all` / `rename` 失敗時は一時ファイルを削除する。書込失敗の通知テストを追加。 |
| B-22 | 不完全 | 中 | `crates/pixhive-application/src/viewing/service.rs` (L306-L308), `settings/nav.rs`, `viewing/tabs/mod.rs` (L383-L385) | ルート正規化（`align_root`）後、`NavExpand` や背面タブ（`background_visit` 経由ならアクティブタブも）の `root` が正規化前パスのまま残り、ツリー展開が外れる・復元時に破棄される。 | `ViewerService::align_root` が `self.model.shelf.align_root(...)` しか呼んでおらず、`NavExpand` とタブの `root` を書き換えていない。 | `NavExpand::align_root(requested, canonical)` を追加して `expanded_root` / `branches` をコンポーネント単位の `strip_prefix` で置換する。`ViewerService::align_root` で `nav` と `background_tabs`（必要なら `self.model.tab.root`）も更新する。単体テストを追加。 |
| B-23 | 不完全 | 小 | `crates/pixhive-application/src/viewing/visit/mod.rs` (L256-L278, L342-L378), `viewing/service.rs` (L217-L237) | F5 等で書籍パスが同名フォルダに変わっても `TabContent::Document` のまま残る。`Document` / `Media` が画像に変わったとき `TabContent::Image` を確認せず更新する。`TreeCache.branches` が更新・削除されず古い子一覧が残る。 | `retarget` L371 が `contents.documents` ではなく `contents.index_of(&path)` を参照。L342 に `TabContent::Image` 判定なし。`adopt` が `self.model.tree.branches` から削除していない。 | L342 は `TabContent::Image(_)` 以外なら `clear_open()`。L371 は `contents.documents.iter().any(...)` へ修正。`adopt` で `self.model.tree.branches.remove(&path)`、`remove_library` で配下を削除する。書籍→フォルダ置換と `TreeCache` 無効化のテストを追加。 |
| B-29 | 不完全 | 小 | `crates/pixhive-presentation/src/menus/mod.rs` (L420, L439-L467) | 低いウィンドウ（最小 240px）で「最近のフォルダ」サブメニューの下位項目とスクロールバー末尾が画面外に見切れる。 | `MainMenuContext` がウィンドウ高さ `h` を持たず、`recent_submenu` が固定値 `.max_h(px(360.))` を使っている。 | `MainMenuContext` と `recent_submenu` に `h` を渡し、`sub_y = (y + 36.).min((h - 40.).max(0.))`、`.max_h(px((h - sub_y - 8.).max(32.).min(360.)))` にクランプする。 |
| B-46 | 不完全 | 小 | `crates/pixhive-infrastructure/src/imaging/raw_preview.rs` (L29-L37) | サイズ検査と `fs::read` の間にファイルが増加・差し替えられると `MAX_RAW_BYTES`（256MiB）上限を突破し得る（TOCTOU）。 | `imaging/mod.rs` と `pdf.rs` は上限付きリーダー化済みだが、`raw_preview::read_file` が `metadata().len()` + `fs::read` のまま。 | `File::open` 1 回に統一し、`.take(MAX_RAW_BYTES.saturating_add(1)).read_to_end(&mut data)` で上限超過をエラーにする。上限超過のテストを追加。 |
| B-50-a | 未着手 | 小 | `crates/pixhive-presentation/src/home/state.rs` (L9-L21, L92-L108), `home/mod.rs` (L315-L332) | ブックマーク／ライブラリのドラッグ中にホームをスクロールすると、ドロップ先のハイライトと実際の移動先がずれる。 | `BookmarkDrag` が `begin_drag()` 時点で `grid_top` 等を固定保持し、スクロール後の更新を受け取っていない。 | `render_home` または `HomeState::scroll` でアクティブな `drag` の `grid_left` / `grid_top` / `cols` / `card_edge` を最新レイアウト値へ同期する。ドラッグ中スクロールのテストを追加。 |
| B-50-b | 未着手 | 中 | `crates/pixhive-presentation/src/input.rs` (L153-L156, L237-L242) | 動画中央を最大化のためにダブルクリックすると、1 回目の `mouse_up` で再生／一時停止が先に切り替わる。 | `click_count == 1` で `media_click = true` になり、1 回目の `mouse_up` で即 `TogglePlayback` を発火している。 | ダブルクリック間隔だけ `TogglePlayback` を遅延させて 2 回目でキャンセルするか、再生トグル領域と最大化ダブルクリック領域を分離する。 |
| B-54 | 新規 | 小 | `crates/pixhive-presentation/src/image_pane/mod.rs` (L98-L110, L290-L396) | 動画から音声のみファイルやエラーのあるメディアへ移動すると、直前動画の `RenderImage`（GPU アトラス）がリーク・残留する。 | `release_view_for_list` は `viewing_media()` の間は呼ばれない。`attach_media` のエラー早期リターンおよび `media.bgra.is_none()` 経路で `clear_media_frame(window)` を呼んでいない。 | `attach_media` のエラー分岐と `media.bgra.is_none()`（または `!media.has_video`）時に `clear_media_frame(window)` を呼ぶ。 |
| B-55 | 新規 | 小 | `crates/pixhive-presentation/src/home/state.rs` (L127-L142), `home/mod.rs` (L84-L95) | ホームカードを 5px 以上ドラッグしてカード外で離すと、`suppressed_click` が `true` のまま残り、次の通常クリックが無視される。 | `handle_mouse_up()` で無条件に `suppressed_click = true` にするが、カード外ドロップでは `on_click` が発火せずフラグが消費されない。 | カード外で離したときにクリアするか、`suppressed_click` を `Option<(bool, usize)>` 等で対象カードに限定（または次フレームでリセット）する。 |
| B-56 | 新規 | 小 | `crates/pixhive-presentation/src/keymap/mod.rs` (L154-L156) | `Ctrl++`（US/JIS 配列で `Shift` 併用が必要）がサムネイル拡大（`StepThumbnails(1)`）として効かない。 | `mods.control_only()` が `!self.shift` を要求するため、`"+"` 入力時の `mods.shift == true` で弾かれる。 | `key == "+"` の場合は `mods.control && !mods.alt && !mods.platform && !mods.function` を許可する。`keymap/tests.rs` にテストを追加。 |

### 低

| ID | 状態 | 難易度 | 対象 | 現象・影響 | 原因 | やること・テスト |
| --- | --- | --- | --- | --- | --- | --- |
| B-36 | 不完全 | 小 | `crates/pixhive-infrastructure/src/imaging/mod.rs` (L64-L67) | 拡張子と中身が違う画像の `metadata()` が `(0, 0)` になり、アニメーション GIF 判定や高速パスが外れる。 | `full()` は `.with_guessed_format()` 済みだが、`read_header()` が呼んでいない。 | `read_header()` に `.with_guessed_format()` を追加する。拡張子不一致画像の `metadata()` テストを追加。 |
| B-37 | 不完全 | 小 | `crates/pixhive-presentation/src/sidebar/state.rs` (L21-L27), `input.rs` (L101-L109) | サイドバー幅ドラッグを上限より右へ動かすと不感帯が生じ、あとでウィンドウを広げたときに幅が急に大きくなる。 | `drag_width` が下限（`152.`）だけクランプし、上限（`title_bar::split_width`）を知らない。 | `handle_mouse_move` からビューポート幅を `Sidebar::drag_width` へ渡し、`title_bar::split_width(viewport_w, x)` でクランプする。 |
| B-42 | 不完全 | 小 | `crates/pixhive-infrastructure/src/window_state.rs` (L61-L64) | 複数インスタンス同時終了時に固定名 `window.ron.tmp` が競合する。`sync_all` なし、失敗時に `.tmp` が残る。 | `persistence/mod.rs` のみ PID 接尾辞＋`sync_all` 化され、`window_state.rs` が未対応。 | `persistence/mod.rs` と同様に PID 付き一時ファイル、`File::create`＋`write_all`＋`sync_all`、`rename`、失敗時削除を行う。原子的保存テストを追加。 |
| B-45 | 不完全 | 小 | `crates/pixhive-application/src/viewing/service.rs` (L217-L237), `viewing/tabs/mod.rs` (L102-L122) | `remove_library` で対象ライブラリのタブを N 件閉じると、`store.save()` が N+1 回呼ばれる。 | ループ内で `close_tab()`（末尾で `save()`）を呼び、ループ後にも `save()` している。 | `save()` なしの `close_tab_inner(&mut self, index: usize) -> bool` を切り出し、`remove_library` ではループ後に 1 回だけ `save()` する。 |
| B-48-a | 残 | 小 | `crates/pixhive-presentation/src/breadcrumb.rs` (L33-L46, L78-L127, L239-L247) | パンくずの現在フォルダ名や長いフォルダ名が `…` 省略ではなく右端で硬くクリップされる。`\\?\UNC\server\share` が `UNC\server\share` になる。 | `seg.current` が `.whitespace_nowrap()` のみで `.min_w_0().truncate()` がない。`strip_verbatim_prefix` が `\\?\` のみ除去。 | 現在セグメントへ `.flex_1().min_w_0().truncate()`（または `.overflow_hidden().text_ellipsis()`）を付ける。`\\?\UNC\` 除去を処理し単体テストを追加。 |
| B-48-b | 残 | 小 | `crates/pixhive-presentation/src/nav_tree/mod.rs` (L56-L59), `sidebar/mod.rs` (L51-L54) | 読めない・削除済みのフォルダやライブラリをクリックしても左ツリーの開閉（`ToggleBranch`）が発火する。 | `command()` が成否を返さず、クリックハンドラが無条件に `ToggleBranch` を続けている。 | `OpenFolder` / `OpenLibrary` の成功・エラー状態（または `command` の戻り値）を確認してから `ToggleBranch` を呼ぶ。 |
| B-50-c | 未着手 | 小 | `crates/pixhive-presentation/src/home/mod.rs` (L21-L26, L211, L246-L251) | ウィンドウ幅が狭いとき（最小 360px − サイドバー）、ホームカードが右端で見切れる。 | `card_size.edge` を `content_w` でクランプせず固定 `props.edge` で描画している。 | `edge = (thumbnail_edge as f32).min(content_w.max(1.))` にクランプし、`h.card_edge` と推定高さにも反映する。狭幅時のテストを追加。 |
| B-50-d | 未着手 | 小 | `crates/pixhive-presentation/src/browser/mod.rs` (L121-L133) | 左ツリーでフォルダをクリックした直後に、`reveal_tree` によりツリーが意図せずスクロールジャンプする。 | `sync_browser_generation` が移動元を区別せず常に `b.reveal_tree = true;` を立てている。 | ツリークリック時は `skip_next_reveal_tree` 等で `reveal_tree` を抑止する（または必要な呼び出し元でのみ立てる）。 |
| B-57 | 新規 | 小 | `crates/pixhive-application/src/viewing/visit/mod.rs` (L142-L153) | ホームからブックマーク／ライブラリを開き、完了前にキャンセル・タブ切替すると、次の無関係な移動完了で `from_home = true` が混入する。 | `suspend_inner()` が `tab.pending_from_home = None;` を忘れており、次の `finish_visit` が消費する。 | `suspend_inner()` に `tab.pending_from_home = None;` を追加する。タブ切替を挟むテストを追加。 |
| B-58 | 新規 | 小 | `crates/pixhive-application/src/viewing/service.rs` (L287-L305) | `tab_count() == 0`（初回復元・ルート取得待ち中）に `OpenHome` すると、後から届いた `Visited` がホームを上書きする。`restoring` が残ると `save()` も飛ばされる。 | `tab_count() == 0` 分岐が `self.suspend()` と `self.model.restoring = None;` を呼ばない。 | `tab_count() == 0` 分岐と `reset_to_home()` で `suspend()` と `restoring = None` を行う。テストを追加。 |
| B-59 | 新規 | 小 | `crates/pixhive-application/src/viewing/update.rs` (L144-L151, L194-L204), `viewing/media.rs` (L61-L67, L97-L100) | メディアの `ready: true`（`duration > 0`）前に `SeekMedia` / `SeekMediaBy` が発火すると、`0.0` に丸められて保存済み再生位置が削除される。 | `execute_media_command` が `ready` / `duration > 0.0` を検査していない。 | `SeekMedia` / `SeekMediaBy` を `snapshot.ready && snapshot.duration > 0.0` でガードする。準備前シークで `pending_seek` と保存位置が維持されるテストを追加。 |
| B-60 | 新規 | 小 | `crates/pixhive-application/src/viewing/tabs/mod.rs` (L161-L209) | 一覧からメディア `A` を開き、`StepMedia(Next)` で `B` へ進んで `Esc`（`local_step(Back)`）すると、一覧選択が `B` ではなく `A` に戻る。 | `local_step` が `!was_document` のときだけ表示中パスで選択を上書きし、メディア／書籍では履歴の `entry.selected` を使う。 | `clear_open()` 前に表示中パスを控え、一覧へ戻った際に `c.index_of(&p)` があれば `browser.selection` に反映する。テストを追加。 |
| B-61 | 新規 | 小 | `crates/pixhive-application/src/viewing/tabs/mod.rs` (L285-L299) | 一覧から開いた表示中に `↑`（`show_image_folder`）を押すと履歴に同じ一覧が重複し、`←` が有効のまま同じ一覧へ戻れる。 | `history.clear_image()` を直接呼び、戻る先が同じフォルダ一覧でも `local_step(Step::Back)` に委譲しない。 | `history.target(Step::Back) == self.folder().map(PathBuf::as_path)` の場合は `local_step(Step::Back)` を呼ぶ。テストを追加。 |
| B-62 | 新規 | 小 | `crates/pixhive-application/src/browsing/mod.rs` (L97-L103), `viewing/queries.rs` (L153-L160) | フォルダ内の画像を全削除して再読込（F5）しても、古い代表画像（`covers`）が返り続ける。 | `BrowserState::accept` が `pending` / `branches` だけ消し、`covers` から `&folder` を削除していない。 | `BrowserState::accept` に `self.covers.remove(&folder);` を追加する。テストを追加。 |
| B-63 | 新規 | 小 | `crates/pixhive-application/src/viewing/update.rs` (L152-L163, L348-L354) | 既に選択中の表示モード（`1`/`2`/`3`）や同じ `spread_cover` を再指定すると、不要な全タブ再計算や `save()` が走る。 | 値の変化チェックがない。 | `self.model.display_mode != mode` および `self.model.spread_cover != cover` でガードする。 |
| B-64 | 新規 | 小 | `crates/pixhive-infrastructure/src/runtime.rs` (L30, L40) | `MediaSnapshot` の `position` / `volume` が `NaN` と有限値の間で変化しても UI へ通知されない場合がある。 | `abs() > EPSILON` が `NaN` を含むと `false` になる。 | `is_nan()` の不一致を明示的に判定し、`media_changed_detects_all_snapshot_fields` に `NaN` テストを追加する。 |
| B-66 | 新規 | 小 | `crates/pixhive-infrastructure/src/playback/cover.rs` (L23-L26) | 音声埋め込みカバーの読み込みで、サイズ検査と `lofty::Probe::open` の間に軽微な TOCTOU がある。 | パスベースの `metadata()` の後に別呼び出しで `Probe::open(path)` している。 | `File` を 1 回だけ開き、上限チェック後に `BufReader::new(file.take(MAX_COVER_FILE_BYTES))` を `lofty` へ渡す。 |
| B-67 | 新規 | 小 | `crates/pixhive-presentation/src/image_cache/mod.rs` (L80-L83) | 既に `self.ready` にある `ImageRequest` が再到着すると、古い `RenderImage` が `window.drop_image` なしで破棄され GPU アトラスがリークする。 | `ImageCache::accept` が `HashMap::insert` で無条件に上書きしている。 | 既存キーがあれば挿入をスキップするか、`retire` コールバックで旧 `Arc<RenderImage>` を解放する。 |
| B-68 | 新規 | 小 | `crates/pixhive-presentation/src/keymap/mod.rs` (L209-L217) | 一覧画面で `Shift+Arrow` や `Ctrl+Shift+Arrow` を押しても `RevealListOnly` が発火し、意図せずスクロールする。 | `reveal_list` が修飾キー（`mods.is_none()`）を検査していない。 | `reveal_list` 条件に `mods.is_none()` を追加する。 |
| B-69 | 新規 | 小 | `crates/pixhive-presentation/src/keymap/mod.rs` (L144-L218) | フォルダ選択ダイアログ中（`ctx.picking`）でも `Ctrl+=/-/0` や `RevealListOnly` が素通りする。 | `Space` / `M` / `F` / `F5` のみが `!ctx.picking` を見ている。 | `resolve_key` の冒頭で `ctx.picking` 時（必要な場合 `escape` を除く）は `None` を返す。 |

## 修正済アーカイブ（2026-12-22 対応分）

- B-26、B-52 で ZIP・PDF キャッシュの解放処理を修正し、ZIP・EPUB・PDF の目次取得中にキャンセルできるようにした。
- B-28、B-47 で再生中の映像・音声形式の変更に対応し、映像ストライド計算のオーバーフローを防止した。
- B-53、B-65 でプレーヤーとバックグラウンド処理の破棄時にスレッドの終了を待つようにした。

## 修正済アーカイブ（2026-12-21 監査分）

以下の項目は 2026-12-21 の監査時点で修正済であり、2026-12-22 の再監査で残存問題が確認されなかった（不完全が見つかった ID は上表へ再掲）。

- **修正済・確認済:** B-15, B-16, B-17, B-18, B-19, B-20, B-21, B-24, B-25, B-27, B-30, B-31, B-32, B-33, B-34, B-35, B-38, B-39, B-40, B-41, B-43, B-44, B-49, B-51
- **不完全のため上表へ再掲:** B-14, B-22, B-23, B-29, B-36, B-37, B-42, B-45, B-46, B-48
- **未着手のため上表へ分割再掲:** B-50（a〜d）
