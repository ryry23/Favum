# UIの変更耐性向上計画（段階1・2）

状態：実装済み・GUI目視確認待ち（段階1・段階2完了・2026-12-21）。新規依存・別クレート化・汎用フレームワーク化は行わず、現行の `pixhive-presentation` と簡易デザインシステム（`theme.rs` / `ui.rs` / `folder_card.rs`）を活かしたまま、段階的に結合を減らす。

[実装状況と計画](README.md) · [軽量デザインシステム案](DESIGN_SYSTEM.md) · [全体デザイン見直し案](DESIGN_REFRESH.md) · [アーキテクチャ](../ARCHITECTURE.md)

## 目的

- 見た目の調整が 1 か所の変更で全体に効くようにする。
- アプリ状態（`Viewer` / `ViewerService`）と描画処理を分離し、片方の変更がもう片方に波及しにくくする。
- 部品ごとに小さな変更で直せる構造にし、将来の単体プレビューや回帰確認をしやすくする。

## 段階1：トークンと薄い共通ヘルパーの整理

既存の `theme.rs` / `ui.rs` を作り直さず、散らばっている頻出値・頻出表現だけを寄せる。

1. **`theme.rs` へ主要寸法・文字サイズを集約**
   - 行高・ボタン高さ・左右余白・アイコンサイズなど、複数画面で共有されている値を最小限だけ定数化する。
   - 一度しか使わないレイアウト固有値（計算式に埋め込まれた係数など）は無理に動かさない。
2. **`ui.rs` に薄い共通ヘルパーを追加**
   - 小アイコンボタン（`RADIUS_SM`、ホバー・非活性の統一）
   - 行・選択ピル（左右余白 `8px`、`RADIUS_CARD`、選択・ホバー色）
   - 既存 `popup()` / `tooltip()` / `h_divider()` と同じ粒度で、複雑なビルダーやトレイト階層は作らない。

## 段階2：描画部品を「表示用データ（Props）」渡しに寄せる

各描画関数が `Viewer` / `Context<Viewer>` / `ViewerService` を直接参照しない形へ、変更頻度が高く分離しやすい部品から順に移す。

### 基本形

- **入口（アダプター）**：`Viewer` のメソッドが `ViewModel` から必要な値だけを取り出し、小さな `struct`（Props）を作って描画関数へ渡す。
- **描画関数**：Props と操作ハンドラ（`ViewerCommand` を返すコールバック等）だけを受け取って `Div` / `AnyElement` を組み立てる。
- **`is_picking()` / `menu.is_some()` / `is_fullscreen()` のガード**は、入口か共通のイベント受付側に集約し、部品ごとの重複を減らす。

### 対象と推奨順

| 順 | 対象 | 現状の結合 | 変更イメージ |
|---|---|---|---|
| 1 | `breadcrumb.rs` | `Segment` は分離済みだが `bookmark_toggle` とクリック処理が `Viewer` を直接参照 | `BreadcrumbProps` + 操作コールバックへ寄せる |
| 2 | `nav_tree/chrome.rs` | アクションバーの描画自体はほぼ独立、クリックだけ `Viewer` を直接参照 | 状態フラグ + 操作コールバックに整理 |
| 3 | `sidebar/mod.rs` / `nav_tree/mod.rs` | `library_row` / `tree_row` が `Viewer` から選択・開閉・ホバーを取得 | `NavRowProps` を渡し、ピル外枠と中身を統一 |
| 4 | `tab_strip/mod.rs` | タブボタン・プレビューカードが `ViewerService` と `TitleBar` を直接参照 | `TabProps` / `TabPreviewProps` を渡す |
| 5 | `menus/parts.rs` / `menus/mod.rs` | 項目生成が `Viewer` に依存する箇所が混在 | 表示データとコマンド発行の分離 |
| 6 | `home/mod.rs` / `browser/mod.rs` | カード・タイルの組み立てとキャッシュ解決・コマンドが一体化 | `folder_card.rs` を軸に描画データを薄く渡す |

## やらないこと

- 新規クレートの追加・新規外部依存の導入
- 既存 `theme.rs` / `ui.rs` / `folder_card.rs` の全面作り直し
- 汎用 UI フレームワークや過度なトレイト抽象化の導入
- 動作変更を混ぜた大規模な一括リファクタリング

## 検証方針

- 1 ステップごとに `./verify.ps1 -Fast`（format / unit / architecture / clippy）を通して振る舞いが変わらないことを確認する。
- 見た目が変わる整理を入れた場合は、実機 GUI で主要画面（ホーム・一覧・左ナビ・タブ・パンくず）を確認する。
