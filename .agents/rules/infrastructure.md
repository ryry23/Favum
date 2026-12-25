---
trigger: glob
description: Infrastructure はポートの実装だけを行う。crates/favum-infrastructure を編集するときに使う。
globs: "**/crates/favum-infrastructure/src/**/*.rs"
---

# Infrastructure

`BackgroundPort` と `SettingsStore` を実装する。スレッド、チャネル、ファイル I/O、デコードを扱う。

- どの結果を現在の表示として採用するかは決めない。表示用と先読み用の区別は、渡された列の順に従う。
- 機械検査済み（`crates/favum-domain/tests/architecture.rs`）：`favum_presentation`、`gpui` を書かない。レビュー確認：`eframe`、`egui` を書かない。完了通知に GPUI の Context を持たない。
- サムネイルをディスクへ保存しない。
- デコードのワーカー数、キューの容量、世代の捨て方を変えるときは `docs/ARCHITECTURE.md` のバックグラウンド処理と合わせる。
- `unsafe` は OS 境界ごとの小さなファイルに閉じ込める。
- 1 つの形式や 1 つの OS API につき 1 ファイルを基本にし、`mod.rs` は振り分けと公開 API だけにする。
