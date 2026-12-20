---
trigger: glob
description: Infrastructure はポートの実装だけを行う。crates/pixhive-infrastructure を編集するときに使う。
globs: "**/crates/pixhive-infrastructure/src/**/*.rs"
---

# Infrastructure

`BackgroundPort` と `SettingsStore` を実装する。スレッド、チャネル、ファイル I/O、デコードを扱う。

- どの結果を現在の表示として採用するかは決めない。表示用と先読み用の区別は、渡された列の順に従う。
- `pixhive_presentation`、`gpui`、`eframe`、`egui` を書かない。完了通知に GPUI の Context を持たない。
- サムネイルをディスクへ保存しない。
- デコードのワーカー数、キューの容量、世代の捨て方を変えるときは `docs/ARCHITECTURE.md` のバックグラウンド処理と合わせる。
