# 動画・音声の自動次ファイル再生設計

## 目的

動画・音声の再生が最後まで到達したとき、同じフォルダ直下（自然順）の次の動画・音声ファイルへ自動で移り、準備完了後に先頭から再生を続ける。
現在のファイルが末尾で次がない場合は、そのまま停止する（ループしない）。

## 現行の挙動

- `crates/pixhive-infrastructure/src/playback/mod.rs` の `Session::advance()` は、メディア終端 (`self.inner.ended`) を検知すると `self.position = self.duration; self.pause();` を行うだけで、再生を停止する。
- `crates/pixhive-application/src/ports/mod.rs` の `MediaSnapshot` には再生終了を表すフィールドがないため、`ViewerService::apply_media_snapshot()` は「自然終了による停止」と「ユーザーの一時停止」を区別できない。
- 手動の次へボタン (`ViewerCommand::StepMedia(Direction::Next)`) は `crates/pixhive-application/src/viewing/update.rs` に実装済みで、同じフォルダ直下の自然順の次ファイルへ移り、タブと戻る履歴を維持する。

## 設計

### 1. `MediaSnapshot` へ終了フラグを追加

- `crates/pixhive-application/src/ports/mod.rs` の `MediaSnapshot` に `pub ended: bool` を追加する（`Default` は `false`）。
- 既存の `Session::snapshot()`（`crates/pixhive-infrastructure/src/playback/mod.rs`）で `ended: self.ended()` を設定する。

### 2. 自然終了の判定と自動遷移

- `crates/pixhive-application/src/viewing/media.rs` の `apply_media_snapshot()` で、スナップショット反映前の再生状態 `let was_playing = self.media.playing;` を控える。
- `snapshot.error.is_none() && was_playing && snapshot.ended` のときだけ、自然終了と判定する。
- 自然終了時:
  - `self.media_neighbor(Direction::Next)` が `Some(path)` を返す場合は、次ファイルへ切り替える。
  - 切り替え処理は `ViewerCommand::StepMedia(Direction::Next)` と共通のヘルパー（例: `step_media(&mut self, direction: Direction, autoplay: bool)`）にまとめ、タブと戻る履歴を維持したまま `selection` を更新し、`autoplay = true` で準備完了後に先頭から再生する。
  - `None`（現在のファイルが末尾）の場合は何もしない（停止状態のまま）。

### 3. 境界条件

- **末尾への手動シーク**: 一時停止中のシークでは `was_playing` が `false` のため自動遷移しない。再生中にシークした場合の挙動は `Seek` コマンド直後の状態と合わせる。
- **エラー発生時**: `snapshot.error.is_some()` のときは自動遷移せず、エラー表示を優先する。
- **世代・パス不一致**: 現行どおり `snapshot.generation != self.loading.generation()` や `media_path()` 不一致のスナップショットは無視する。
- **非再生画面・非アクティブタブ**: `!self.viewing_media()` のときは現行どおり無視する。
- **1件のみのフォルダ**: `media_neighbor(Direction::Next)` が `None` になるため停止する。

### 4. 非ゴール

- 先頭ファイルへのループ再生。
- 自動連続再生のオン／オフ設定や UI 追加。
- フォルダをまたいだ再生。

## 変更対象（予定）

- `crates/pixhive-application/src/ports/mod.rs` — `MediaSnapshot::ended` 追加
- `crates/pixhive-infrastructure/src/playback/mod.rs` — `Session::snapshot()` で `ended` を設定
- `crates/pixhive-application/src/viewing/media.rs` — `apply_media_snapshot()` で自然終了時に次ファイルへ自動遷移
- `crates/pixhive-application/src/viewing/update.rs` — `StepMedia` の切り替え処理を共通ヘルパー化
- `crates/pixhive-application/src/viewing/tests.rs` — 自動遷移・末尾停止・エラー非遷移・手動一時停止非遷移の単体テスト
- `docs/VIEW.md` — 再生終了時の自動次ファイル再生・末尾停止の仕様を追記

## 検証方針

- `ViewerService` の単体テストで以下を確認する:
  1. 再生中のファイルが `ended = true` になったとき、次の動画・音声へ移り `autoplay` により再生が開始されること。
  2. 末尾のファイルが `ended = true` になったとき、ファイルは変わらず停止状態のままになること。
  3. `was_playing = false` で `ended = true` が届いても自動遷移しないこと。
  4. `error.is_some()` かつ `ended = true` のときは自動遷移しないこと。
- 実装後、`verify.ps1` および実機での動画・音声の最後まで再生確認を行う。
