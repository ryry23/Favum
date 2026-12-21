# バグ管理表（中以下）

2026-12-21 のコード監査で見つかった中以下の不具合・改善候補を管理する。最重要・高の項目（#1〜#13）は個別コミットで先に修正し、ここでは #14 以降を記録する。

## 中

| ID | 状態 | 対象 | 現象・影響 | 原因 |
| --- | --- | --- | --- | --- |
| B-14 | 修正済 | `crates/pixhive-infrastructure/src/persistence/mod.rs` (L114-L128, L134) | 設定保存のデバウンスが 1000ms ではなく約 200ms で切れる。また `write_file` の失敗が `let _ = ...` で握りつぶされ、`SaveFailed` が実質到達不能。 | 200ms スライスの `wait_timeout` で `timeout.timed_out()` 時に即 `break` している。書込エラーを上位へ返していない。 |
| B-15 | 修正済 | `crates/pixhive-infrastructure/src/runtime.rs` (L24-L35) | `MediaSnapshot` の `ended` / `duration` / `path` / `has_video` / `width` / `height` だけが変化した場合に UI へ通知されない。 | `media_changed` の比較対象が 7 フィールドのみで上記が抜けている。 |
| B-16 | 修正済 | `crates/pixhive-application/src/viewing/update.rs` (L144-L151), `media.rs` (L146-L164) | メディア準備完了（`ready: true`）前に手動シークすると、古い `pending_seek` に上書きされて戻る。 | `seek_media_to` が `media_state.pending_seek` をクリアしていない。 |
| B-17 | 修正済 | `crates/pixhive-application/src/viewing/service.rs` (L307-L318) | 再生中のまま終了すると、直前の再生位置が保存されない。 | `Drop for ViewerService` が `record_current_media_position()` を呼ばずに `save()` している。 |
| B-18 | 修正済 | `crates/pixhive-application/src/viewing/update.rs` (L205-L210), `settings/mod.rs` (L33-L39) | `SetVolume(NaN/Inf)` / `StepVolume(NaN/Inf)` で音量が 100% になる。 | `is_finite()` を検査せず `settings::volume()` へ渡し、非有限値が `1.0` に丸められる。 |
| B-19 | 修正済 | `crates/pixhive-application/src/viewing/visit/mod.rs` (L38-L49), `queries.rs` (L186-L196) | 中クリックで開いたメディアタブから、左ツリーの同じフォルダをクリックしても一覧へ戻れない。 | `Media` の `can_navigate(Step::Back)` が前ファイル移動可否を返すため、`local_step(Step::Back)` が no-op になる。 |
| B-20 | 修正済 | `crates/pixhive-application/src/viewing/service.rs` (L291-L304) | 同じルート内の画像・書籍・メディア閲覧中に `OpenRoot` しても一覧へ切り替わらない（`docs/UI.md` 不一致）。 | `open_registered` が `self.folder() != Some(&path)` だけを見て `self.state().viewing` を確認していない。 |
| B-21 | 修正済 | `crates/pixhive-application/src/viewing/restore.rs` (L175) | 再起動復元時に、他ルートを含む全タブの `FolderContents` がアクティブタブ（Home 含む）に混ざる。 | `self.model.tab.browser.contents = state.contents;` で無差別に上書きしている。 |
| B-22 | 修正済 | `crates/pixhive-application/src/viewing/service.rs` (L288-L290), `domain/src/shelf.rs` (L69-L87) | ルート正規化（`align_root`）時に `NavExpand`、背面タブの `root`、配下ブックマーク／最近開いたフォルダが更新されない。 | `shelf.align_root` の完全一致置換のみを実行している。 |
| B-23 | 修正済 | `crates/pixhive-application/src/viewing/visit/mod.rs` (L324-L354), `service.rs` (L201-L221) | F5（`retarget`）で同パスの種別が変わると古い `TabContent` が残り得る。また `TreeCache`（`branches`）が削除・更新されず陳腐化／残留する。 | `retarget` が現在バリアントを見ずに別種別へフォールスルーする。`TreeCache` を無効化する経路がない。 |
| B-24 | 修正済 | `crates/pixhive-infrastructure/src/background/workers.rs` (L99-L128) | タブプレビュー処理でパニックが 1 回起きるとプレビュースレッドが永久停止する。 | `decode_scoped` が `catch_unwind` で囲まれていない。 |
| B-25 | 修正済 | `crates/pixhive-infrastructure/src/imaging/mod.rs` (L323-L394) | L8 JPEG が `MAX_ALLOC`（256MiB）検査を通過した後、RGBA 化で最大 1GiB 割り当て得る。 | `exceeds_alloc` を RGBA（4ch）ではなく元チャンネル数（1 / 3）で判定している。 |
| B-26 | 修正済 | `crates/pixhive-infrastructure/src/document/mod.rs` (L62-L64), `pdf.rs` (L147) | タブ終了後も `ZIP_CACHE` がファイルハンドル、`PDF_CACHE` が最大 512MiB の PDF 本体を保持し続ける。Windows でアーカイブのリネーム・削除を阻害する可能性がある。 | スレッドローカル／グローバルの単一スロットキャッシュを解放する契機がない。 |
| B-27 | 修正済 | `crates/pixhive-infrastructure/src/playback/audio.rs` (L95-L101), `state.rs` (L97-L106) | 一時停止→再開のたびに最大 200ms の音声が飛んで映像・時計とずれる。 | `pause()` が `IAudioClient::Reset()` を呼び、投入済み未再生 PCM を破棄している。 |
| B-28 | 修正済 | `crates/pixhive-infrastructure/src/playback/reader.rs` (L334-L341, L499-L529) | 再生中のフォーマット変化で映像が乱れ得る。EOF 付近のシークで直前のフレームが残り得る。 | `MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED` を無視し、`seek()` が空読み／EOS 時も旧 `first_frame` を再掲する。 |
| B-29 | 修正済 | `crates/pixhive-presentation/src/menus/mod.rs` (L420-L445) | 低いウィンドウで「最近のフォルダ」サブメニューの下位項目が画面外に見切れてクリックできない。 | ビューポート高さに対するクランプとスクロールがない。 |
| B-30 | 修正済 | `crates/pixhive-presentation/src/image_pane/mod.rs` (L113), `lib.rs` (L331-L336) | サイドバー表示中の画像デコード要求枠が実際より大きく、メモリとデコード時間を余分に使う。 | `placement.width` から `placement.left`（サイドバー幅）を引かずに要求幅を計算している。 |
| B-31 | 修正済 | `crates/pixhive-presentation/src/image_cache/mod.rs` (L204-L211) | `prepare_view` の早期 `retire` が `current` 対象を除外せず、表示予定のテクスチャを解放し得る。 | `!displayed_set.contains(r) && next_set.contains(r)` に `current` チェックがない。 |
| B-32 | 修正済 | `crates/pixhive-presentation/src/tab_strip/mod.rs` (L88), `layout.rs` (L38-L40) | 高 DPI 環境でタブプレビュー要求が 512px ではなく 256px になる（`docs/LOADING.md` 不一致）。 | `layout::thumbnail_request` が DPI スケールを無視して固定 `256` を返す。 |
| B-33 | 修正済 | `crates/pixhive-presentation/src/nav_tree/model.rs` (L124-L130) | 選択中フォルダと別の兄弟フォルダを展開してスクロールすると、非祖先の選択中フォルダがその下に固定表示される。 | `active_passed` が親子関係を検証せず `pinned` へ追加している。 |
| B-34 | 修正済 | `crates/pixhive-presentation/src/keymap/mod.rs` (L154-L221) | `f5` / `enter` / 矢印 / `1..3` が修飾キーを無視して発火する。`Ctrl+=/-/0` がホーム画面でも有効（`docs/UI.md` 不一致）。 | `mods.is_none()` および `!ctx.is_home` チェックが抜けている。 |
| B-35 | 修正済 | `crates/pixhive-application/src/viewing/service.rs` (L222-L238, L301) | 失敗するブックマーク／ライブラリを開いたあと、ホームへ戻る履歴が壊れる。 | `Visit` 成功前に `self.model.tab.from_home` を上書きしている。 |

## 低・エッジケース・堅牢化

| ID | 状態 | 対象 | 現象・影響 | 原因 |
| --- | --- | --- | --- | --- |
| B-36 | 修正済 | `crates/pixhive-infrastructure/src/imaging/mod.rs` (L137-L155) | 拡張子と中身が不一致な非 JPEG 画像がデコード失敗する。 | `ImageReader::open(path)` で `.with_guessed_format()` を呼んでいない。 |
| B-37 | 修正済 | `crates/pixhive-presentation/src/sidebar/state.rs` (L21-L27) | サイドバー幅ドラッグを上下限外へ動かすと、逆方向へ戻すときに不感帯が生じる。 | `drag_width` にクランプ前の生 `x` を保存している。 |
| B-38 | 修正済 | `crates/pixhive-presentation/src/home/mod.rs` (L259-L269, L300-L302) | ブックマークとルートが空のホーム、または表紙要求が空のホームで前タブのキャッシュ／待機要求が解放されない。 | 早期リターンで `image_cache.prepare` / `service.request_images` を飛ばしている。 |
| B-39 | 修正済 | `crates/pixhive-presentation/src/tab_strip/metrics.rs` (L90-L93), `tab_strip/mod.rs` (L52-L53) | タブを 5px 以上ドラッグして元位置へ離すと `MoveTab(i, i)` が発火し UI 状態がリセットされる。 | `destination()` が `from == target` でも `Some(from)` を返す。 |
| B-40 | 修正済 | `crates/pixhive-infrastructure/src/filesystem/mod.rs` (L105-L107, L124-L132) | 読めないエントリが 1 件あるだけでフォルダ全体が開けなくなる。 | `read_dir` の単一エラーで `contents.error` を立て、`visit()` が全体失敗扱いする。 |
| B-41 | 修正済 | `crates/pixhive-infrastructure/src/playback/cover.rs` (L21-L31) | 音声埋め込みカバー読み込みにファイルサイズ／画像サイズ上限がない。 | `lofty::Probe::open(path)?.read()` を事前上限なしで呼んでいる。 |
| B-42 | 修正済 | `crates/pixhive-infrastructure/src/persistence/mod.rs` (L150-L159), `window_state.rs` (L61-L64) | 複数インスタンス同時書き込み時に固定名 `*.ron.tmp` が競合する。`sync_all` なし。 | 一時ファイル名が固定。 |
| B-43 | 修正済 | `crates/pixhive-application/src/viewing/visit/mod.rs` (L58, L81-L90) | `finish_visit` の早期リターン時に `tab.nav.step` がクリアされず残る。 | `pending.take()` 後に検証失敗した場合 `step` を消していない。 |
| B-44 | 修正済 | `crates/pixhive-application/src/viewing/tabs/mod.rs` (L161-L208) | `local_step`（Esc / `ShowList` / `Forward`）で `save()` が呼ばれない。 | 異常終了・強制終了時に表示／一覧状態が失われ得る。 |
| B-45 | 修正済 | `crates/pixhive-application/src/viewing/update.rs` (L280-L283), `service.rs` (L206-L220) | no-op な `RevealCurrentFolder` で不要な `save()`、`remove_library` で複数回 `save()` が走る。 | 変更有無を見ずに保存し、ループ内で都度保存している。 |
| B-46 | 修正済 | `crates/pixhive-infrastructure/src/imaging/mod.rs` (L160-L168), `raw_preview.rs` (L30-L34), `document/pdf.rs` (L161-L164) | サイズ検査と `fs::read` の間に TOCTOU がある。 | `metadata().len()` 検査後に上限付きリーダーではなく `fs::read` している。 |
| B-47 | 修正済 | `crates/pixhive-infrastructure/src/playback/reader.rs` (L207), `audio.rs` (L32) | 異常な動画幅／音声メタデータで `u32` 乗算がオーバーフローし得る。 | `(width * 4)` や `sample_rate * block_align` が `checked_mul` ではない。 |
| B-48 | 一部修正済 | `crates/pixhive-presentation/src/breadcrumb.rs` (L34, L223-L230), `nav_tree/mod.rs` (L56-L59, L323-L328) | `\\?\` 接頭辞差でパンくず非表示、長名クリップ、フォルダ取得失敗時でも `ToggleBranch` 発火、選択ダイアログ中のサイドバーリサイズ抑止漏れ。 | パス正規化・`is_picking()` ガードを修正済。長名省略・`ToggleBranch` 成否チェックは残。 |
| B-49 | 修正済 | `src/main.rs` (L41-L44, L78-L106) | ウィンドウ復元時のタイトルバー判定が `y + 14.` 固定（中央は `18.`）かつ `visible_bounds()` ではなく `bounds()` を参照している。 | タスクバー領域を含む判定になり得る。 |
| B-50 | 未着手 | `crates/pixhive-presentation/src/home/mod.rs` (L215, L255, L312-L315), `input.rs` (L233-L238), `browser/mod.rs` (L128) | 狭幅時のホームカード見切れ、ブックマークドラッグ中のスクロール追従漏れ、動画中央ダブルクリックの 1 回目での再生トグル、左ツリークリック時の `reveal_tree` によるスクロールジャンプ。 | レイアウトクランプ・スナップショット更新・クリック判定・フラグ制御の改善余地。 |
| B-51 | 修正済 | `crates/pixhive-presentation/src/tab_strip/mod.rs` (L101-L103) | 同一プレビュー ID で 2 枚目が届いた場合、旧 `preview.image` に `window.drop_image` が呼ばれない。 | 上書き時に旧画像を解放していない。 |
| B-52 | 修正済 | `crates/pixhive-infrastructure/src/background/mod.rs` (L448-L457) | 終了時の `WorkerBackend::drop` が中断チェックなしの `document::outline` スレッドを `join` し、大きな PDF/EPUB/ZIP で終了がブロックし得る。 | `read_frames` が `stopped` を途中参照しない。 |
