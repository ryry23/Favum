# アーキテクチャ改修 引き継ぎ（段階6残り）

[改修計画](ARCH_REFACTOR.md) · [計画一覧](README.md) · [現行設計](../ARCHITECTURE.md) · [検証](../TESTING.md)

2026-12-20 時点（コミット `38a59b2`）。`verify.ps1 -Scope All`（156件・clippy・リリースビルド）通過済み。

## 完了済み

- **段階1（完了）**: `ids.rs`（`VisitId` / `PreviewId` / `OpenId` / `Epoch` / `Generation`）、`error.rs`（`ViewerError`）、`window_state.rs`、`tests/architecture.rs` 強化
- **段階2（完了）**: `tab_content.rs` / `tabs.rs`（`TabContent` / `Tabs`）
- **段階3（完了）**: `domain/library.rs` の `Library` 移行
- **段階4（完了）**: `effect.rs` / `EffectRunner` / `runtime.rs`（`Runtime`）、`BackgroundEvent::Media` / `SaveFailed`、`Runtime::poll` 差分検知、`ViewerService` を `Box<dyn EffectRunner>` のみに切替、`src/main.rs` を `Runtime::new` 経由に変更、`crates/pixhive-application` 内の `self.backend` 直接呼び出し 0 件、`harness.rs` に `FakeRunner` と `impl EffectRunner for FakeBackend` 追加
- **段階5（完了）**: `#[path]` 廃止、`Modal::PickingFolder` / `Modal::allows`、`Model` 切り出し、`tree.rs`（`TreeCache`）・`preview.rs`（`PreviewState`）・`media.rs`（`MediaState`）を `Model` へ本移行、`library.rs` 切り出し、`list_nav` 等の未使用コード削除、`service.rs` の薄い shell 化（180行、`queries.rs` / `update.rs` / `media.rs` へ分割、`a00fdf2`）
- **段階6（一部完了）**: `view_model.rs` / `presentation/text.rs` / `ViewerService::view_model` / `keymap.rs`（GPUI `actions!`・`key_bindings()`）、`Entity<ImageCache>` 共有化（`3d63db5`）、`VolumePopup` / `SeekBar` の `Entity` 化（`e9b50e2`）、`Sidebar` の `Entity` 化（`c1b7d13`）、`Browser`（`thumbnail_wheel` 含む）の `Entity` 化（`4948b17`）
- **段階7（完了）**: Cargo workspace 化（`pixhive-domain` / `pixhive-application` / `pixhive-infrastructure` / `pixhive-presentation` の 4 クレート）

## 残り作業

### 段階6（残り）: Presentation の子 Entity 化
対象: `crates/pixhive-presentation/src/`

- `TitleBar`（`tab_drag` / `hover_tab` / `tab_preview` / `tab_tip_at` / `hover_nav`）と `ImagePane`（`image_clicks` / `direction` / `wheel_*` / `media_frame` / `media_click`）を GPUI `Entity` に分割し、各自のホバー・ドラッグ・ホイール積算を持つ。
- 子から `Viewer` へは `EventEmitter` で `ViewerCommand` を送る。`Viewer` だけが `ViewerService` を持つ。
- 完了条件: `verify.ps1 -Scope All` が通過し、実画面で代表シナリオ・キー割り当て・全画面・タブドラッグ・ホイールを確認。

## 作業時の注意点

- 変更前に `& "C:\Program Files\Git\cmd\git.exe" status --short` で未コミット作業がないか確認する。
- 開発ツールは PATH に入れない。`cargo fmt` 等は `scripts/toolchain.ps1` の `Use-PixHiveToolchain` を使う。
- 検証は `$env:PATH = "C:\Program Files\Git\cmd;" + $env:PATH; powershell -ExecutionPolicy Bypass -File .\verify.ps1 -Scope All`（高速確認時は `-SkipBuild`）。
- 1 段階（1 切り出し）ごとに検証・コミットして小さく進める。
- 完了時は `docs/plans/ARCH_REFACTOR.md` と `docs/plans/README.md` の状態を最新化する。
