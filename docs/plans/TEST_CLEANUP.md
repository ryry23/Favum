# テストコード リファクタリング計画

[計画一覧・状態](README.md) · [検証](../TESTING.md)

2026-12-20 作成。全体リファクタ後のテストコード見直しとして、可読性・重複削減・過剰テストの整理・不足箇所の補完・実行時間の改善を段階的に行う。

## 目的と観点

1. **巨大・神テストの解消**: 1ファイルや1関数に関心が詰まっているものを、観点ごとに分割する。
2. **観点が分かりづらいテストの改善**: 何を守っているテストかが一目で分かる命名・構造にする。
3. **無駄・過剰（やりすぎ）の削減**: 重複したセットアップや、実装の細かい呼び方に依存しすぎて脆いテストを整理する。
4. **必須部分の網羅漏れ確認**: テストが薄い層・領域を洗い出して補完する。
5. **ボトルネック（遅い・不安定なテスト）の改善**: 実ファイル I/O や `sleep` などの待ち時間を計測して必要なら改善する。

## 進め方

1. **まとめ（本計画）**: 現状の棚卸しと対象・方針の整理
2. **分割・削除・追加**: 合意した箇所の分割、不要テストの削除、不足テストの追加
3. **計測**: テスト実行時間の計測、遅い・不安定なテストの特定
4. **修正**: ボトルネックの解消と最終確認（`./verify.ps1 -Scope All`）

## 現状の棚卸し（2026-12-20 時点）

### クレート別テスト数

| クレート | ファイル数 | `#[test]` 数 | 主な特徴 |
|---|---|---|---|
| `pixhive-domain` | 3 | 8 | 小規模・純粋ロジック |
| `pixhive-application` | 12 | 70 | `viewing/tests.rs` に 37 件 / 2,116 行が集中 |
| `pixhive-infrastructure` | 10 | 48 | `background/tests.rs` に `thread::sleep`、各所に実 I/O |
| `pixhive-presentation` | 9 | 41 | `layout.rs` に 14 件、`keymap.rs` は 922 行に表駆動 1 件 |

### 主なリファクタリング対象候補

#### 1. `crates/pixhive-application/src/viewing/tests.rs`（2,116 行 / 37 テスト）
ファイル分割（`viewing/tests/` 配下へのモジュール分割）の最優先候補。

| 関数・ブロック | 行数（目安） | 課題 |
|---|---|---|
| `picking_permission_table_covers_every_command_variant` | 約 250 行 | 長大。`mod picking_table` ごと別ファイル化候補 |
| `application_error_messages_match_current_output` | 約 197 行 | 長大。`mod error_table` ごと別ファイル化候補 |
| `folder_click_reuse_table_on_single_list_tab` | 約 150 行 | 長大。クリック規則の表・検証を整理候補 |
| `mod ordering`（`open_root_activates_context_before_scanning_folder` ほか） | 約 410 行 | `mod ordering` ごと別ファイル化候補 |
| `nav_expand_is_exclusive_persistent_and_separate_from_selection` | 約 69 行 | 複数の関心が混在 |
| `favorites_filter_outside_paths_and_keep_tabs_when_removed` | 約 62 行 | 複数の関心が混在 |
| `mode_survives_folder_changes_and_restart` | 約 57 行 | 複数の関心が混在 |
| `media_steps_keep_history_and_play_only_after_ready` | 約 56 行 | 複数の関心が混在 |

分割案の例:
- `viewing/tests/mod.rs`（共通セットアップ・小さなシナリオ）
- `viewing/tests/ordering.rs`
- `viewing/tests/picking.rs`
- `viewing/tests/errors.rs`
- `viewing/tests/favorites.rs`（お気に入り・履歴・ツリー展開）
- `viewing/tests/navigation.rs`（クリック規則・タブ・送り操作）

#### 2. 計測でボトルネックを確認する候補
- `crates/pixhive-infrastructure/src/background/tests.rs`: `thread::sleep(Duration::from_millis(1))` を含む
- `crates/pixhive-infrastructure/src/window_state.rs`: 一時ディレクトリと実ファイル読み書き
- `crates/pixhive-infrastructure/src/document/mod.rs`: 実ファイルの作成・削除
- `crates/pixhive-infrastructure/src/playback/mod.rs`: 時間依存の挙動があるか確認

#### 3. 網羅・過剰のチェック観点
- **過剰・脆い**: `Call` 列や内部手順に結びつきすぎているテスト、似た初期状態での重複検証
- **網羅不足候補**:
  - `pixhive-application/src/viewing/modal.rs`（1 件）
  - `pixhive-application/src/viewing/tab_content.rs`（1 件）
  - `pixhive-application/src/viewing/tab.rs`（1 件）
  - `pixhive-application/src/settings/mod.rs`（1 件）
  - `pixhive-infrastructure/src/document/pdf.rs`（1 件）
  - `pixhive-presentation/src/window.rs`（1 件）

## 次に決めること

- まず `viewing/tests.rs` を上記モジュール構成に分割してよいか
- 計測ステップ（`cargo test` の実行時間確認）を分割の前にやるか、後にやるか（現在は「分割・削除・追加 → 計測 → 修正」の順で合意）

## 実施結果（2026-12-20）

### 1. `viewing/tests.rs` の分割（完了）
2,116 行の単一ファイルを `crates/pixhive-application/src/viewing/tests/` 配下の 6 ファイルへ分割。
`verify.ps1 -Scope All` パス（Rust テスト 167 件、release ビルドあり）。

| ファイル | 行数 | テスト数 |
|---|---:|---:|
| `mod.rs` | 527 | 12 |
| `picking.rs` | 444 | 2 |
| `ordering.rs` | 354 | 9 |
| `navigation.rs` | 300 | 6 |
| `favorites.rs` | 300 | 7 |
| `errors.rs` | 205 | 1 |

### 2. 計測結果（完了）
`verify.ps1 -Scope All` 合計 13.25s（`unit` 7.86s の大半はコンパイル時間）。

| クレート | 件数 | テスト実行時間 |
|---|---:|---:|
| `pixhive-domain` | 8 | 0.00s |
| `pixhive-application` | 71 | 0.00s |
| `pixhive-presentation` | 38 | 0.00s |
| `pixhive-infrastructure` | 48 | 0.40s |

テスト実行自体にボトルネックはなし。

### 3. 1テストのみのモジュール確認（一部完了）
- `modal.rs`: `#[allow(dead_code)]` で未配線。実際の `picking` 検証は `picking.rs` で網羅済み。
- `tab_content.rs` / `settings/mod.rs` / `window.rs`: 小さな純粋ロジックに対して的確な 1 テストがあり、過不足なし。
- 未確認: `tab.rs` / `document/pdf.rs`。
