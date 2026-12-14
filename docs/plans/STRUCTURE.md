# 構成の見直し

[計画一覧・状態](README.md) · [ユビキタス言語](../GLOSSARY.md) · [現在の設計](../ARCHITECTURE.md)

機能は増やさない。名前と責務を、変更のたびに追える状態にする。

## 1. ユビキタス言語（ここまで）

[用語集](../GLOSSARY.md)を現行のタブ、お気に入り、世代、要求辺に合わせた。別名もコードへ反映済み。選択中のタブは `tab`、背面のタブは `BackgroundTabs`、履歴への画像記録は `record_image`、展開結果の保持は `ImageCache`。

## 2. 責務の分離

2026-12-15 にファイルを型へ合わせた。対応は [設計](../ARCHITECTURE.md)。手順の記録は [保守のための構成見直し](REFACTOR_MAINTENANCE.md)。
