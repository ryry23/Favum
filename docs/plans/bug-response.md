# Favum バグ対応書

- 調査日: 2026-12-25
- 状態: 対応完了（全 16 件を個別コミットで修正・`./verify.ps1 -Fast` 通過）
- 対象: `favum-domain`, `favum-application`, `favum-infrastructure`（`playback` 含む）, `favum-presentation`, `src/main.rs`
- 調査方針: 全4クレートおよび `src/main.rs` を監査し、**実コードで裏取りできた不具合のみ**を記載。推測・スタイル提案・`docs/` に明記された意図的仕様は除外。
- 検出件数: **計 16 件**（Critical: 0 / High: 0 / Medium: 10 / Low: 6）

---

## 一覧サマリー

| ID | 重要度 | 領域 | 概要 | 対象ファイル |
| :--- | :--- | :--- | :--- | :--- |
| BUG-01 | Medium | Application | `Navigation::arrived` が `executables` を省略し選択インデックスがずれる・失われる | `crates/favum-application/src/navigation/mod.rs:44-51` |
| BUG-02 | Medium | Application | `finish_visit` が別フォルダ移動時に再生中の動画・音声の再生位置を破棄する | `crates/favum-application/src/viewing/visit/mod.rs:122-157` |
| BUG-03 | Medium | Infrastructure | `read_header()` が `.with_guessed_format()` を呼ばず拡張子不一致画像が壊れる | `crates/favum-infrastructure/src/imaging/mod.rs:68-86` |
| BUG-04 | Medium | Playback | `Playback::ended()` が `0.05s` 以下の短いメディアで即終了扱い・末尾 50ms 手前で早期終了扱いになる | `crates/favum-infrastructure/src/playback/state.rs:70-82` |
| BUG-05 | Medium | Playback | `Opened::seek()` が新フレーム未到達時に直前の映像フレームを `Playback::bgra` に残す | `crates/favum-infrastructure/src/playback/reader.rs:336-346` |
| BUG-06 | Medium | App / Playback | `clamp_volume` が `NaN` を通過させ `ISimpleAudioVolume` 等へ伝播する | `crates/favum-application/src/ports/mod.rs:50-52` |
| BUG-07 | Medium | Presentation | タブドラッグの挿入インジケータが no-op スロットでも常時表示される（死んだ条件） | `crates/favum-presentation/src/title_bar.rs:357-360` |
| BUG-08 | Medium | Presentation | `Frame::contains_content` が `y < self.bottom` を検証せずフッター操作が画像ペインへ漏れる | `crates/favum-presentation/src/layout/mod.rs:132-136` |
| BUG-09 | Medium | Presentation | ライセンスモーダルが `Escape` で閉じず、背後でショートカットキーが発火する | `crates/favum-presentation/src/lib.rs:137-149`, `input.rs:174-225` |
| BUG-16 | Medium | Presentation | 右側サムネイル一覧にスクロールバーがなく、現在位置の把握とドラッグ移動ができない | `crates/favum-presentation/src/browser/mod.rs:50-92`, `browser/state.rs:144-156` |
| BUG-10 | Low | Infrastructure | EXIF Orientation 抽出で `u16 as u8` の切り詰めが行われる | `crates/favum-infrastructure/src/imaging/exif_thumb.rs:122-125` |
| BUG-11 | Low | Playback | `MF_MT_AUDIO_NUM_CHANNELS` の `u32 as u16` 切り詰めが未検査 | `crates/favum-infrastructure/src/playback/reader.rs:211`, `audio_stream.rs:113-116` |
| BUG-12 | Low | Playback | `refresh_audio_format()` で `old_out.clock_seconds()` が `None` のとき `audio.clock_offset` が進まない | `crates/favum-infrastructure/src/playback/reader.rs:416-423` |
| BUG-13 | Low | Playback | `Opened::read_sample()` がフォーマット変更と同時に届いた `MF_SOURCE_READERF_ENDOFSTREAM` を捨てる | `crates/favum-infrastructure/src/playback/reader.rs:623-625` |
| BUG-14 | Low | Presentation | 音量ドラッグ終了時の `handle_mouse_up` が早期 `return` し他ドラッグ状態の解除をスキップする | `crates/favum-presentation/src/input.rs:146-169` |
| BUG-15 | Low | Presentation | 極小ビューポートで `layout::rects` が負の幅・高さを返す | `crates/favum-presentation/src/layout/mod.rs:5-19` |

---

## 詳細と修正方針

### Medium（優先対応）

#### BUG-01: `Navigation::arrived` が `contents.executables` を省略し選択インデックスがずれる・失われる
- **場所**: [navigation/mod.rs](../../crates/favum-application/src/navigation/mod.rs#L44-L51)
- **根拠**:
  `FolderContents` の並び順は `folders`, `documents`, `media`, `executables`, `images`（`browsing/mod.rs` の `index_of` に定義済み）。しかし `Navigation::arrived` は独自に `.chain()` を書いて `executables` を漏らしている。
  ```rust
  contents
      .folders
      .iter()
      .chain(contents.documents.iter())
      .chain(contents.media.iter())
      .chain(contents.images.iter().map(|i| &i.path))
      .position(|p| p == selected)
  ```
- **発生条件・影響**:
  1. `.exe` を1件以上含むフォルダで、`exe` やその後ろにある画像を選択して別フォルダへ移動する。
  2. 戻る・進むで元のフォルダへ戻る。
  3. `.exe` を選択していた場合は `None`（選択喪失）、画像を選択していた場合は `executables.len()` 分だけ左にずれた誤った項目が選択される。
- **修正方針**:
  - `crates/favum-application/src/navigation/mod.rs` の上記 `.chain(...)` 一式を `contents.index_of(selected)` に置き換える。
  - 単体定義の重複をなくすことで、将来項目種別が増えても再発しない。
- **回帰テスト**:
  - `FolderContents` に `folders` / `documents` / `media` / `executables` / `images` をすべて含め、`executable` パスと `image` パスの両方で `Navigation::arrived` の戻り値が `contents.index_of(...)` と一致することを検証する。

---

#### BUG-02: `finish_visit` が別フォルダ移動時に動画・音声の再生位置を破棄する
- **場所**: [visit/mod.rs](../../crates/favum-application/src/viewing/visit/mod.rs#L122-L165)
- **根拠**:
  `swap_tab`, `close_tab`, `show_image_folder`, 同一フォルダへの `go_to`, `execute_navigate`, `Drop for ViewerService` はすべて `visit::suspend(model)` を経由して `media::record_current_media_position(model)` を呼んでいる。
  一方、別フォルダへの直接移動（`OpenRoot`, `OpenLibrary`, `OpenBookmark`, `OpenFolder`, サイドバー/ツリークリック）で通る `visit::start` → `finish_visit` は `suspend` を呼ばず、`model.tab.arrive(folder, contents)`（142行目）と `activate(model)`（150行目）を実行する。`activate` は `model.media_state.reset()`（195行目）で `snapshot.position` を `0.0` に消去するため、直後の `save_settings(model, store)`（155行目）までに現在位置が記録されない。
- **発生条件・影響**:
  1. 動画・音声を開いて途中まで再生する（例: `position = 42.5`）。
  2. サイドバー・ブックマーク・ライブラリ・ツリーから別フォルダを開く。
  3. 再開位置 `42.5` が保存されず、次に開いたとき先頭（または古い位置）から再生される。
- **修正方針**:
  - `crates/favum-application/src/viewing/visit/mod.rs` の `finish_visit` 内、移動先の検証が通って `model.tab.reset_root(...)` / `model.tab.arrive(...)` を呼ぶ前に以下を追加する：
    ```rust
    if model.viewing_media() {
        media::record_current_media_position(model);
    }
    ```
  - 検証失敗・中断した移動では誤って記録しないよう、`visit::start` ではなく `finish_visit` の採用確定後に呼ぶ。
- **回帰テスト**:
  - `crates/favum-application/src/viewing/tests/media.rs` でメディアを開いて `BackgroundEvent::Media`（`position = 42.5`）を流した後、別フォルダへ `OpenFolder` / `OpenRoot` → `Visited` 完了させ、保存設定の `media_positions` に `(media_path, 42.5)` が入っていることを確認する。

---

#### BUG-03: `read_header()` が `.with_guessed_format()` を呼ばず拡張子不一致画像が壊れる
- **場所**: [imaging/mod.rs](../../crates/favum-infrastructure/src/imaging/mod.rs#L68-L86)
- **根拠**:
  ```rust
  fn read_header(path: &Path) -> Option<FileHeader> {
      let reader = ImageReader::open(path).ok()?;
      let format = reader.format();
      let mut decoder = reader.into_decoder().ok()?;
  ```
  `bytes_header()` やフォールバック経路とは異なり、`.with_guessed_format()` が抜けている。`ImageReader::open(path)` は拡張子のみから形式を推定するため、実体と拡張子が食い違うファイルで `into_decoder()` が失敗し `None` を返す。
- **発生条件・影響**:
  JPEG やアニメーション GIF を `.png` / `.webp` などの別拡張子で保存したファイルを開いたとき：
  - `metadata(path)` が `0x0` を返す。
  - `fit_long_side(0, 0, frame_w, frame_h)` になり縦横比に応じた適正サイズ計算が効かない。
  - `animate && format == Some(ImageFormat::Gif)` が偽になり、アニメーションが静止画に落ちる。
  - JPEG DCT 縮小や PNG/BMP 行縮小の高速経路をすべて取りこぼす。
- **修正方針**:
  - `read_header()` 69行目を以下に修正する：
    ```rust
    let reader = ImageReader::open(path).ok()?.with_guessed_format().ok()?;
    ```
  - 既存の `format` 取得は `with_guessed_format()` 後の `reader.format()` を使うためそのまま正しく動く。
- **回帰テスト**:
  - 有効なアニメーション GIF（または縦長 JPEG）を `.png` 拡張子の一時ファイルへ書き出し、`metadata()` が非ゼロ寸法を返すこと・`decode_display()` がアニメーションフレームを保持することを確認する。

---

#### BUG-04: `Playback::ended()` が短いメディアで即終了扱い・末尾 50ms 手前で早期終了扱いになる
- **場所**: [playback/state.rs](../../crates/favum-infrastructure/src/playback/state.rs#L70-L82)
- **根拠**:
  ```rust
  pub(super) fn ended(&self) -> bool {
      if self.duration > 0. {
          self.position >= self.duration - 0.05
      } else {
          #[cfg(windows)]
          { self.inner.ended }
          #[cfg(not(windows))]
          { false }
      }
  }
  ```
- **発生条件・影響**:
  - `0.0 < duration <= 0.05` のメディアでは `duration - 0.05 <= 0.0` となり、`position == 0.0` のオープン直後から `ended() == true` を返す。`worker.rs:77` の再生開始時処理が不要な `seek(0.0)` を走らせ、再生中ずっと `snapshot.ended == true` になる。
  - 通常メディアでも末尾 50ms 以内で一時停止・シークして再生を再開すると、残りの再生より先に `seek(0.0)` で先頭へ戻ってしまう。
- **修正方針**:
  - `advance()` が `self.inner.ended == true` のときに既に `self.position = self.duration` へスナップしているため、`Playback::ended()` では Windows で `self.inner.ended` をそのまま返し、非 Windows で `false` を返すように変更する。
- **回帰テスト**:
  - `state.rs` の単体テストで、`duration = 0.03, position = 0.0` および `duration = 10.0, position = 9.96`（`inner.ended == false`）のときに `ended() == false` となることを検証する。

---

#### BUG-05: `Opened::seek()` が新フレーム未到達時に直前の映像フレームを `Playback::bgra` に残す
- **場所**: [playback/reader.rs](../../crates/favum-infrastructure/src/playback/reader.rs#L336-L355)
- **根拠**:
  `seek()` は `video.first_frame = None;` で先頭フレームのキャッシュを消すが、呼び出し側の `*frame`（`Playback::bgra`）をクリアせずに `pull_due_video(...)` を呼ぶ。
- **発生条件・影響**:
  先頭フレームが `0.5s` 以降にあるような遅延開始動画で `0.5s` 以降まで再生してから `seek(0.0)` すると、新フレームがまだ期限未到達（`frame` が更新されない）のため、シーク前の古い映像フレームが表示されたまま残る。
- **修正方針**:
  - `Opened::seek()` 内の `if self.video.is_some()` ブロックで `video.first_frame = None;` と併せて `*frame = None;` を実行する。
  - UI 側が `frame_id` 変化で表示テクスチャを破棄している場合は `*frame_id = frame_id.saturating_add(1);` も併せて検討する。
- **回帰テスト**:
  - `reader_tests.rs` の `video-delay.avi` 系テストで、`0.5s` 以降まで進めてから `seek(0.0)` し、`frame.is_none()` を検証する。

---

#### BUG-06: `clamp_volume` が `NaN` を通過させ `ISimpleAudioVolume` 等へ伝播する
- **場所**: [ports/mod.rs](../../crates/favum-application/src/ports/mod.rs#L50-L52)
- **根拠**:
  ```rust
  pub fn clamp_volume(volume: f32) -> f32 {
      volume.clamp(0., 1.)
  }
  ```
  Rust の仕様上 `f32::NAN.clamp(0., 1.)` は `f32::NAN` を返す。結果として `worker.rs` の保存値・`MediaSnapshot.volume`・`ISimpleAudioVolume::SetMasterVolume` に `NaN` が渡る。ソフトウェア音量フォールバック経路では `(sample * NaN).round().clamp(...) as i16 == 0` となり、無音のまま `snapshot.volume` が `NaN` を報告する。
- **修正方針**:
  - `clamp_volume` を非有限値に対して安全な値（例: `if volume.is_finite() { volume.clamp(0., 1.) } else { 1. }`）に修正する。
- **回帰テスト**:
  - `clamp_volume(f32::NAN).is_finite()` と `clamp_volume(f32::INFINITY) == 1.0`、`clamp_volume(f32::NEG_INFINITY) == 0.0` を検証する。

---

#### BUG-07: タブドラッグの挿入インジケータが no-op スロットでも表示される（死んだ条件）
- **場所**: [title_bar.rs](../../crates/favum-presentation/src/title_bar.rs#L357-L360), [tab_strip/metrics.rs](../../crates/favum-presentation/src/tab_strip/metrics.rs#L172-L176)
- **根拠**:
  `TabDrag::destination(&self)` は移動先が `self.from` と同じとき `None` を返すため、`Some(self.from)` を返すことは構造上ない。
  ```rust
  // tab_strip/metrics.rs:172-176
  pub(crate) fn destination(&self) -> Option<usize> {
      let slot = self.slot?;
      let target = slot - usize::from(slot > self.from);
      (target != self.from).then_some(target)
  }
  ```
  しかし呼び出し側の `title_bar.rs:359` は `drag.destination() != Some(drag.from)` と書いており、`None != Some(drag.from)` が常に `true` になる。
- **発生条件・影響**:
  非ホームタブを 5px 以上ドラッグし、元タブ自身や直後の境界・ホーム固定時の slot 0 上に合わせると、ドロップしても移動しない位置に挿入バーが常時表示される。
- **修正方針**:
  - `title_bar.rs:359` の `drag.destination() != Some(drag.from)` を `drag.destination().is_some()` に変更する。
- **回帰テスト**:
  - 表示判定ヘルパーを置くか、既存の `tab_strip/metrics.rs` テストで `slot: None`, `Some(from)`, `Some(from + 1)` が `destination().is_none()` であることを明示確認する。

---

#### BUG-08: `Frame::contains_content` が `y < self.bottom` を検証せずフッター操作が画像ペインへ漏れる
- **場所**: [layout/mod.rs](../../crates/favum-presentation/src/layout/mod.rs#L132-L136)（呼び出し元: `input.rs:13, 30, 42, 245, 276`）
- **根拠**:
  ```rust
  impl Frame {
      pub fn contains_content(self, x: f32, y: f32) -> bool {
          y >= self.top && x >= self.left
      }
  }
  ```
  ウィンドウ表示でフッターが表示中（高さ 38px）でも `self.bottom` を超えた下端領域を `true` と判定する。
- **発生条件・影響**:
  画像・動画のウィンドウ表示中にフッターバー上で以下を行うと画像ペイン側の操作として誤処理される：
  - 中クリック: `escape()` が呼ばれて閲覧が閉じる。
  - 右クリック: フッター上に画像コンテキストメニューが開く。
  - ホイール: ページ送りや音量変更が走る。
- **修正方針**:
  - `layout/mod.rs:134` を `y >= self.top && y < self.bottom && x >= self.left` に修正する。
  - 左クリックによるフッター操作・シーク開始は `input.rs` 内で `in_image` より前に処理されるため影響しない。
- **回帰テスト**:
  - `layout/tests.rs` の `compute_frame_handles_normal_and_fullscreen` で、`!normal.contains_content(300., normal.bottom)` と `!normal.contains_content(300., normal.bottom + 18.)` を追加する。

---

#### BUG-09: ライセンスモーダルが `Escape` で閉じず、背後でショートカットキーが発火する
- **場所**: [lib.rs](../../crates/favum-presentation/src/lib.rs#L137-L149), [input.rs](../../crates/favum-presentation/src/input.rs#L174-L225)
- **根拠**:
  `licenses::modal` は `self.licenses_open` で全画面オーバーレイを描画しマウス/スクロールを遮断しているが、`Viewer::escape` も `Viewer::handle_key_down` も `self.licenses_open` を確認していない。
- **発生条件・影響**:
  三本線メニュー → 「ライセンス」でモーダルを開いた状態で：
  - `Escape` を押すとモーダルは開いたまま背後の画像表示・全画面が解除される。
  - `Ctrl+W`, `Ctrl+O`, 矢印キーなどの操作が背後の画面へそのまま実行される。
- **修正方針**:
  - `Viewer::escape`（`lib.rs:137`）の先頭に以下を追加する：
    ```rust
    if self.licenses_open {
        self.licenses_open = false;
        cx.notify();
        return;
    }
    ```
  - `Viewer::handle_key_down`（`input.rs:174`）の先頭で `self.licenses_open` が `true` の場合は、`event.keystroke.key` が `"escape"`（修飾キーなし等）のときのみ `self.escape(window, cx)` を呼び、それ以外のキーは何もせず `return` する。
- **回帰テスト**:
  - 可能であればモーダル中キー処理の純粋関数テストを追加し、`Escape` 以外がすべて無視されることを固定する。

---

#### BUG-16: 右側サムネイル一覧にスクロールバーがない
- **場所**: [browser/mod.rs](../../crates/favum-presentation/src/browser/mod.rs#L50-L92), [browser/state.rs](../../crates/favum-presentation/src/browser/state.rs#L144-L156)
- **根拠**:
  - `browser_grid_frame` は `overflow_hidden()` ＋ `on_scroll` で独自の `offset` を動かす仮想スクロールだが、スクロールバーの描画・入力処理が未実装。
  - `crates/favum-presentation/src/` 内で `overflow_y_scroll()` を使っているのは `menus/submenus.rs:25` と `licenses.rs:83` の2か所のみ。
- **発生条件・影響**:
  - 多数の項目を含むフォルダを開いても、一覧全体の長さ・現在位置・末尾までの距離が視覚的に分からない。
  - ホイール／トラックパッドなしで一気に先頭・末尾・任意位置へ移動できない。
- **修正方針**:
  - `browser/state.rs` にスクロールバー用の純粋計算（`ScrollbarMetrics { track_y, thumb_y, thumb_h, max_offset }` 等）を追加し、`total_height = count.div_ceil(columns) as f32 * pitch` が `height` を超えるときだけ算出する（最小つまみ高さを確保）。
  - `browser/mod.rs` の `browse()` で `grid` 上にトラック＋つまみの固定 `div` 2要素を重ねて描画する（要素数は固定のためアイテム数が増えても描画コストは増えない）。
  - つまみのドラッグおよびトラッククリックに対応する場合は、`Browser` にドラッグ状態（開始 Y・開始 `offset` 等）を持たせ、既存の `handle_mouse_move` / `handle_mouse_up`（`input.rs`）で `offset` 更新と解除を行う。
  - ドラッグ中は既存の `mark_scroll_active(cx)` を通して `scrolling` 状態にし、先読み（`overscan`）を一時停止してジャンプ時のデコード集中を抑える。
- **回帰テスト**:
  - `total_height <= height` のときにスクロールバー非表示（`None`）になること。
  - `offset = 0.0` で先頭、`offset = max_offset` で末尾につまみが収まり、最小高さ下限と逆算（ドラッグ座標 → `offset`）が `0.0..=max_offset` にクランプされることを検証する。

---

### Low（軽微・エッジケース）

#### BUG-10: EXIF Orientation 抽出で `u16 as u8` 切り詰め
- **場所**: [exif_thumb.rs](../../crates/favum-infrastructure/src/imaging/exif_thumb.rs#L122-L125)
- **根拠**:
  `value` は `u16` だが `Orientation::from_exif(value as u8)` としているため、上位バイトが捨てられる（例: `0x0106` が `6` = `Rotate90` と誤認される）。`imaging/mod.rs:101` では `u8::try_from(v)` を正しく使っている。
- **修正方針**:
  ```rust
  orientation = u8::try_from(value)
      .ok()
      .and_then(Orientation::from_exif)
      .unwrap_or(Orientation::NoTransforms);
  ```
- **回帰テスト**:
  - `exif_thumb.rs` の既存テスト付近に、type `3` / count `1` / value `0x0106u16` で `Orientation::NoTransforms` になるテストを追加する。

---

#### BUG-11: `MF_MT_AUDIO_NUM_CHANNELS` の `u32 as u16` 切り詰め未検査
- **場所**: [playback/reader.rs](../../crates/favum-infrastructure/src/playback/reader.rs#L211), [playback/audio_stream.rs](../../crates/favum-infrastructure/src/playback/audio_stream.rs#L113-L116)
- **根拠**:
  `GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS)` を `as u16` で直接縮小している。`audio_stream.rs` では `.max(1)` の後に `as u16` しているため、`0x1_0000` の倍数は `0` になる（下流の `channels.max(1)` でゼロ除算は回避されるが異常値を拒否できない）。
- **修正方針**:
  - `u16::try_from(raw)` で変換し、`0` またはオーバーフロー時は `PlaybackError::UnsupportedFile` を返す。
- **回帰テスト**:
  - `read_audio_format` が `0` および `0x1_0000` チャンネルをエラーで拒否することを確認する。

---

#### BUG-12: `refresh_audio_format()` で `old_out.clock_seconds()` が `None` のとき `audio.clock_offset` が進まない
- **場所**: [playback/reader.rs](../../crates/favum-infrastructure/src/playback/reader.rs#L416-L423)
- **根拠**:
  `old_out.clock_seconds()` が `None` を返した場合、`audio.clock_offset` が据え置かれたまま新しい `AudioOut` が `0.0` から開始するため、`sync_clock()` のクロックが巻き戻り、追いつくまで進行が停止する。
- **修正方針**:
  - `AudioStream` 等に直近で取得できたクロック値を保持し、`old_out.clock_seconds()` が `None` の場合はその値で `audio.clock_offset` を進める。

---

#### BUG-13: `Opened::read_sample()` がフォーマット変更と同時の `MF_SOURCE_READERF_ENDOFSTREAM` を捨てる
- **場所**: [playback/reader.rs](../../crates/favum-infrastructure/src/playback/reader.rs#L623-L625)（呼び出し側: `reader.rs:573-579`）
- **根拠**:
  `MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED` が立っていると `MF_SOURCE_READERF_ENDOFSTREAM` の判定へ到達せず即座に `SampleRead::FormatChanged(data)` を返すため、EOS が失われて余分な `ReadSample` 呼び出しが発生する。
- **修正方針**:
  - `SampleRead::FormatChanged { data: Option<SampleData>, eos: bool }` のように EOS フラグも保持し、呼び出し側で `eos == true` のとき即座にストリームの `eos` を立てる。

---

#### BUG-14: 音量ドラッグ終了時の `handle_mouse_up` が早期 `return` し他ドラッグ状態の解除をスキップする
- **場所**: [input.rs](../../crates/favum-presentation/src/input.rs#L146-L169)
- **根拠**:
  `self.volume.read(cx).is_dragging()` 分岐が `return;` で終わるため、`sidebar.stop_resizing()`, `home.handle_mouse_up()`, `track_tab(..., true)`, `finish_seek(...)`, `take_media_click()` が実行されない。
- **修正方針**:
  - 早期 `return` を廃止し、`let handled_volume = ...;` で記録したうえで他状態の解除を常に走らせる（`was_media_click` の再生トグルのみ `!handled_volume` でガードする）。

---

#### BUG-15: 極小ビューポートで `layout::rects` が負の幅・高さを返す
- **場所**: [layout/mod.rs](../../crates/favum-presentation/src/layout/mod.rs#L5-L19)（関連: `image_pane/mod.rs:185`, `image_pane/media.rs:83`）
- **根拠**:
  `split_width` の最小幅 `152.0` + `5.0` = `157.0` 未満の幅や、タイトルバー高さ `36.0` 未満の高さで `layout::rects` が呼ばれると、`let h = height.min(width / sum);` が負になり、負の `[w, h]` が描画へ渡る。
- **修正方針**:
  - `layout::rects` 先頭で `if width <= 0. || height <= 0. || sum <= 0. { return vec![]; }` とガードする。
  - `image_pane/media.rs:83` 等の `[0]` インデックスアクセスは `if let Some(rect) = ...first().copied()` に変える。
- **回帰テスト**:
  - `layout/tests.rs` に `rects(-10., 100., &[1.0])` と `rects(100., -10., &[1.0])` が空になるテストを追加する。

---

## 推奨する修正順序

1. **バッチ 1（`favum-application`）**: BUG-01, BUG-02, BUG-06（`clamp_volume`）
2. **バッチ 2（`favum-infrastructure` 非 playback）**: BUG-03, BUG-10
3. **バッチ 3（`favum-infrastructure/playback`）**: BUG-04, BUG-05, BUG-11, BUG-12, BUG-13
4. **バッチ 4（`favum-presentation`）**: BUG-07, BUG-08, BUG-09, BUG-14, BUG-15, BUG-16

各バッチごとに該当単体テストを追加し、`./verify.ps1 -Fast` で検証する。

---

## 監査済み・問題なしと確認した主な領域

- `favum-domain`: `shelf.rs`, `navigation/mod.rs`, `viewing/display_unit.rs`, `viewing/mod.rs`
- `favum-application`: `loading/mod.rs`, `settings/mod.rs`（`trim_media_positions` の上限200件含む）, `viewing/background_tabs/mod.rs`, `viewing/tabs/`, `viewing/restore/mod.rs`, `viewing/media.rs`
- `favum-infrastructure`: `background/`（`in_flight` 解除・終了順序・`catch_unwind`）, `filesystem/`（`canonicalize` / symlink / reparse point 検査・自然順ソート）, `document/`（ZIP パストラバーサル防止・キャッシュ世代・上限検査）, `persistence/` & `window_state.rs`（原子的書き込み・旧フォルダ移行・画面外復元）, `exe_icon.rs`（GDI ハンドル解放ガード）
- `favum-infrastructure/playback`: `engine.rs`（COM/MF 初期化と解放対）, `mf.rs`（ロック解放ガード）, `audio.rs`（バッファ解放ガード・`checked_mul`）, `video_stream.rs`（負ストライド・オーバーフロー・境界検査）, `worker.rs`（コマンド統合・終了処理）, `sync.rs`
- `favum-presentation`: `ImageCache` の寿命管理と `drop_image`（二重解放なし）, `SlotAnimation` / `TabPreview` の画像解放, `ui::file_name_parts` / `nav_item::split_bracket_prefix` の UTF-8 境界安全性
