---
trigger: glob
description: Presentation の入力、描画、ImageCache。crates/pixhive-presentation を編集するときに使う。
globs: "**/crates/pixhive-presentation/src/**/*.rs"
---

# Presentation

入力を `ViewerCommand` に変換し、描画する。操作の意味を変えるときは `pixhive-product` スキルと `docs/SPEC.md` の該当文書に合わせる。

- `pixhive_infrastructure`、`std::fs`、`rfd`、`image::ImageReader` を直接呼ばない。フォルダ選択はコマンド経由。
- `ImageCache` のマップは分けない。受領、確定、予算、再利用は同じ保持先を使う。
- 完了の回収は `render` の `poll` のままにする。アイドル時の定周期ポーリングを足さない。
- 左右端の判定と配置計算は、GPUI を引かない関数とテストに置く。
- 画面なしの最大化判定を、OS で最大化できた確認と呼ばない。
