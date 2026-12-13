# ユビキタス言語

仕様・実装・テストで同じ意味に同じ語を使用する。日本語表記は **フォルダ** に統一し、長音を付けない。

| 日本語 | コード上の名称 | 定義 |
| --- | --- | --- |
| 画像 | `Image` | 1つの画像ファイルの識別情報。デコード済みデータやテクスチャとは別物 |
| 画像情報 | `ImageMetadata` | EXIF回転反映後の幅・高さ。取得失敗は0寸法で表す |
| フォルダ | `Folder` / `folder` | 画像一覧の取得元。現在は標準ライブラリの `PathBuf` を使用し、独立した型は設けない |
| 起点フォルダ | `AppSettings.root` | 閲覧範囲の最上位 |
| 現在フォルダ | `AppSettings.folder` | 表示している訪問先の保存値 |
| 移動管理 | `Navigation` | 移動要求と復元情報を管理する |
| 移動履歴 | `NavigationHistory` | 訪問順の履歴項目と現在位置 |
| 履歴項目 | `HistoryEntry` | フォルダ、選択パス、スクロール量 |
| 戻る・進む・親へ | `Step::Back / Forward / Up` | 一覧でのフォルダ移動。画像の前後移動とは独立 |
| フォルダ内容 | `FolderContents` | 直下の子フォルダと、順序付きの画像一覧、取得エラー |
| 一覧の選択位置 | `BrowserState.selection` | 子フォルダ、画像の順で並べたときの位置 |
| 画像一覧 | `ImageList` | 決められた順序の `Image` の列 |
| 表示モード | `DisplayMode` | 通常表示か見開き表示か |
| 通常表示 | `DisplayMode::Single` | 画像を1枚ずつ表示するモード |
| 見開き表示 | `DisplayMode::Spread` | 表紙・画像の縦横に従って表示単位を作るモード。常に2枚とは限らない |
| 表示単位 | `DisplayUnit` | 一度に表示する1枚または2枚の画像。元の画像一覧内の範囲を持つ |
| 先読み | `prefetch` | 現在の表示の読み込み完了後、周辺の表示単位を準備する処理。前後各5組まで |
| 閲覧状態 | `ViewerState` | 選択画像、一覧／画像表示、表示モード、表示単位の情報 |
| 一覧取得状態 | `BrowserState` | フォルダ内容の取得結果・処理中の要求・起点変更の世代 |
| 次へ／前へ | `Next` / `Previous` | 現在の表示モードに沿った次／前への移動。入力方向とは独立した操作 |
| アプリ設定 | `AppSettings` | 起点、最後のフォルダ、全フォルダ共通の表示モード。OSウィンドウ状態は別途window.ron に保存 |
| 画像読み込み要求 | `ImageRequest` | 画像のパス、必要な最大辺、閲覧世代 |
| デコード済み画像 | `DecodedImage` | 寸法と非乗算RGBAバイト列。GUI非依存 |
| 描画用画像 | `RenderImage` | GPUI用のBGRAデータ。Presentationだけが保持 |

## 命名規則

- 型は `ViewerState` / `ViewerService` / `ViewerCommand`、機能ディレクトリは動名詞の `viewing/` を使用する。`viewer` と `viewing` を無秩序に置き換えない。
- 設定は `Settings` に統一し、同義の `Preferences` は使用しない。
- 見開きの組み合わせは `DisplayUnit` / `display_units` で扱う。`Spread` は表示モード名と描画配置に用いる。
- 写真も扱うため、ドメインの型に `Page`・`Book`・`Pagination` を導入しない。「表紙」は先頭画像の扱いを説明する仕様上の語。
- `FolderContents` と `ImageList` を区別し、曖昧な `Listing`・`files` を業務上のモデル名にしない。
- 技術用語の `MouseWheelUnit::Page` や旧保存形式の `spread_folders` は外部仕様との互換性のために残す。ドメインの用語と混同しない。
