---
trigger: glob
description: Presentation の入力、描画、ImageCache。crates/favum-presentation を編集するときに使う。
globs: "**/crates/favum-presentation/src/**/*.rs"
---

# Presentation

入力を `ViewerCommand` に変換し、描画する。操作の意味を変えるときは `favum-product` スキルと `docs/SPEC.md` の該当文書に合わせる。

- 機械検査済み（`crates/favum-domain/tests/architecture.rs`）：`favum_infrastructure`、`std::fs`、`rfd`、`image::ImageReader` を直接呼ばない。フォルダ選択はコマンド経由。
- `ImageCache` のマップは分けない。受領、確定、予算、再利用は同じ保持先を使う。
- 完了の回収は `render` の `poll` のままにする。アイドル時の定周期ポーリングを足さない。
- 判定と計算（左右端、表示範囲、ドラッグ先、配置）は GPUI を使わない関数とテストに置く。
- 画面なしの最大化判定を、OS で最大化できた確認と呼ばない。
- 子 Entity のフィールドを `Viewer` から書き換えない。その Entity のメソッドを呼ぶ。
- 色は `theme.rs` の定数だけを使う。行の高さや余白などの寸法は、`theme.rs` か `layout.rs` の名前付き定数にする。
- 機械検査済み（`crates/favum-domain/tests/architecture.rs`）：UI に表示する日本語文言（ラベル・ツールチップ・メニュー・エラー文言・既定タブ名）は `text.rs` に集約し、他ファイルの非テストコードに直書きしない。
- 描画関数は「計算 → 組み立て → イベント登録」の順に並べる。組み立てが 120 行を超えたら部分要素ごとの関数に分ける。
