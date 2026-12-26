# ユビキタス言語

仕様・実装・テストで同じ意味に同じ語を使用する。日本語表記は **フォルダ** に統一し、長音を付けない。

目次: 用語表 / [命名規則](#命名規則)

| 日本語 | コード上の名称 | 定義 |
| --- | --- | --- |
| Favum | `favum` | Windows 用画像ビューアーの製品名。クレート名は `favum`、環境変数接頭辞は `FAVUM_` |
| 画像 | `Image` | 1 つの画像ファイルの識別情報。デコード済みデータやテクスチャとは別物 |
| 画像情報 | `ImageMetadata` | EXIF 回転反映後の幅・高さ。取得失敗は 0 寸法で表す |
| フォルダ | `Folder` / `folder` | 画像一覧の取得元。現在は `PathBuf` を使用 |
| 閲覧タブ | `TabState` | 一覧・ホーム・画像・書籍・動画・音声を切り替え、履歴と閲覧位置を保持する単位 |
| 仮の閲覧タブ | `pending_open` | フォルダ取得完了前にタブ列へ出す閲覧タブ。フォルダ種別、表示名は末尾フォルダ名。保存しない |
| タブの中身 | `TabContent` | フォルダ一覧（`Folder`）、ホーム（`Home`）、画像（`Image`）、書籍（`Document`）、動画・音声（`Media`） |
| タブ列 | `Tabs` | `background_tabs/mod.rs` の非選択タブ配列、`active`、`mru`、背面で開く待ち行列を保持する型 |
| タブの選択履歴 | `Tabs.mru` | タブを閉じたときの戻り先を決める履歴。セッション内のみ保持 |
| 起点フォルダ | `TabState.root` | タブの閲覧範囲の最上位 |
| 一時起点 | `TabState.root`（ライブラリ外） | ライブラリ外のフォルダを開いたときの起点。サイドバーに追加・表示しない |
| 現在フォルダ | `TabState.folder()` | 移動履歴の現在の訪問先 |
| 戻り元 | `from_home` / `from_list` | 戻る操作でホームへ戻るか、一覧へ戻るか、戻らないか（新しいタブ開き）の区別 |
| 移動管理 | `Navigation` | 移動要求と復元情報を管理する |
| 移動履歴 | `NavigationHistory` | 訪問順の履歴項目と現在位置 |
| 履歴項目 | `HistoryEntry` | フォルダ、画像表示中の画像パス、一覧の選択パス、スクロール量 |
| 戻る・進む・親へ | `Step::Back / Forward / Up` | 一覧でのフォルダ移動（画像の前後移動とは独立） |
| 移動先 | `Destination` | 開こうとしているフォルダ（起点変更・履歴・外部パス・子フォルダ） |
| 訪問結果 | `Visit` | 起点検証済みの起点、フォルダ、フォルダ内容 |
| フォルダ内容 | `FolderContents` | 直下の子フォルダ、書籍、動画・音声、実行ファイル、順序付き画像一覧、取得エラー |
| 書籍 | `documents` / `Document` | フォルダ内の EPUB・ZIP・CBZ・PDF。画像の送り順には含めない |
| 動画・音声 | `media` / `Media` | フォルダ内の対応動画・音声。画像の送り順・書籍とは別 |
| ジャケット画像 | `cover.rs` | 音声ファイルに埋め込まれたカバーアート画像 |
| 再生 | `playback` | 動画・音声の再生・停止・シーク処理 |
| 再生状態 | `Playback` | 1 件の動画・音声の再生位置・時計・終了判定を保持する型（旧 `Session`） |
| 再生位置履歴 | `media_positions` | 動画・音声の続きから再開するための記録（最大 200 件、`app-settings.ron` に保存） |
| 再生エラー | `PlaybackError` | `infrastructure/playback` 内部の失敗種類。境界で `ViewerError` へ変換 |
| 書籍エラー | `DocumentError` | `infrastructure/document` 内部の失敗種類。境界で `ViewerError` へ変換 |
| 画像エラー | `ImagingError` | `infrastructure/imaging` 内部の失敗種類。境界で `ViewerError` へ変換 |
| 音量 | `volume` | `0.0`〜`1.0`。アプリ全体で保持・復元 |
| フレーム | `frame` | 書籍内の 1 枚（EPUB/ZIP/CBZ は収録画像、PDF はページ描画結果） |
| 一覧の選択位置 | `BrowserState.selection` | 一覧の並び順における選択位置 |
| 画像一覧 | `ImageList` | 順序付きの `Image` 列 |
| タブ種別 | `TabKind` | `Home` / `Folder` / `Image` / `Document` / `Media` の 5 種 |
| タブプレビュー | `TabPreviewTarget` | ホバー対象タブの起点・パス・フレーム情報 |
| フッター | `FooterRect` | シークバーを置く帯 |
| メディア操作部 | `MediaLayout` | 動画・音声の操作ボタン、トラック、時間表示、音量スライダー配置 |
| トラック | `TrackRect` | 横位置を閲覧位置・再生位置へ変換する範囲 |
| 表示モード | `DisplayMode` | `Single`（1枚表示）、`ToLeft`（見開き・右開き）、`ToRight`（見開き・左開き） |
| 一覧表示スタイル | `ListViewStyle` / `list_view_style` | フォルダ一覧の表示形式。`Tile`（正方形タイル、初期値）と `List`（ヘッダー付き行リスト） |
| 列スタイルサイズ | `list_row_edge` | 列スタイル専用のサイズ段（96, 128, 160, 224, 320, 448, 560。初期値 224）。`thumbnail_edge` とは別管理 |
| 一覧行メタデータ | `ListItemMeta` | 列スタイルで非同期取得するサイズ・更新日時・音声タグ（アーティスト・アルバム・長さ） |
| サムネイル枠 | `thumbnail_edge` | 一覧・ホームの 1 枠の一辺（96, 128, 160, 224, 320, 448, 560。初期値 224、間隔 6） |
| 表紙を単独表示 | `spread_cover` | 見開きで先頭 1 枚を単独表示するか（初期値 `true`） |
| 表示単位 | `DisplayUnit` | 一度に表示する 1 枚または 2 枚の画像範囲 |
| 先読み | `prefetch` | 現在表示完了後に前後各 5 組まで準備する処理 |
| 閲覧状態 | `ViewerState` | 選択画像、一覧／画像表示、表示単位の情報 |
| 一覧取得状態 | `BrowserState` | フォルダ内容の取得結果、処理中要求、一覧世代 |
| 一覧の引き継ぎ | `hand_over` | タブ切替時に走査済み内容・代表画像・ツリー分岐を旧タブから新タブへ移す操作 |
| 代表画像 | `cover_image` | 子フォルダカードの先頭画像（書籍の「表紙」とは別） |
| フォルダカード | `FolderCard` / `folder_card.rs` | 一覧・ホーム共用の代表画像／輪郭アイコン付きカード UI |
| 次へ／前へ | `Direction::Next / Previous` | 現在の表示モードに沿った画像の移動 |
| 選択中のタブ | `Model.tab` | いま操作している閲覧タブ |
| タブ位置 | `active` | 表示順の中での選択中タブ番号 |
| 保存するタブ | `SavedTab` | 再起動用のフォルダ、画像パス、一覧選択パス、スクロール量、戻り元、起点、ホーム判定 |
| 本棚 | `Shelf` / `shelf.rs` | `bookmarks` / `roots` / `recent` の 3 つをまとめて保持するドメイン型（旧 `Library`） |
| ブックマーク | `bookmarks` | ショートカットフォルダ。ホーム上でドラッグ並び替え可 |
| ライブラリ | `roots` | 「フォルダを開く…」/`Ctrl+O` で追加した起点フォルダ群 |
| 最近開いたフォルダ | `recent` | 三本線メニュー「最近のフォルダ ▶」の新しい順最大 10 件 |
| ホーム | `Home` / `HomeState` / `home/` | ブックマークとライブラリを一覧するトップ画面 |
| サイドバー | `sidebar` | アクションバーとライブラリのフォルダツリー（幅はタブ間共有） |
| アクションバー | `nav_tree/chrome.rs` | サイドバー最上端 36px の帯（「現在のフォルダへ移動」「すべて閉じる」「サイドバーをたたむ」） |
| 上部固定表示 | `nav_tree/mod.rs` + `nav_tree/model.rs` | スクロールで外れた見出し・祖先フォルダを上部へ最大 5 行固定（Sticky Scroll） |
| 新しいタブ | `NewHomeTab` | タブ列右端の「＋」ボタン |
| ナビ開閉 | `NavExpand` | ライブラリで展開中の起点と起点ごとのサブフォルダ展開（タブ間共有） |
| ツリー展開 | `expanded` | 起点内で開いているフォルダ |
| パンくずバー | `breadcrumb.rs` | フォルダ一覧上部の 28px 相対パスバー（左端に栞トグル） |
| パンくず項目 | `Segment` | パンくずバーの各階層要素 |
| シークバー | `seek_bar` | 画像表示領域下部の閲覧位置／再生位置バー |
| 全画面 | fullscreen | OS の全画面状態（タブには保存せず最大化とも別） |
| 画面 | `Viewer` | ウィンドウ 1 つの入力と描画 |
| 閲覧世代 | `Generation` / `generation` | 選択中タブの画像・ヘッダー結果を区別する番号 |
| 一覧世代 | `Epoch` / `epoch` | フォルダ取得結果を区別する番号 |
| 要求枠 | `width`, `height` | 展開結果を収める幅と高さ（一覧は 256、320px 超の大きい段は 512。画像表示は DPI 倍の 256 単位切上げ・最大 4096） |
| 移動要求 ID | `VisitId` | 最新の移動要求を採用するための番号 |
| プレビュー要求 ID | `PreviewId` | 最新のタブプレビュー要求を採用するための番号 |
| 背面で開く要求 ID | `OpenId` | 背面タブのフォルダ取得を区別する番号 |
| エラー | `ViewerError` | 画面に出す失敗の種類 |
| ウィンドウ状態 | `WindowStateStore` / `SavedWindow` | `window.ron` の読み書きと値 |
| 表示要求 | `display` | いま画面に必要な未取得画像の列 |
| 画像キャッシュ | `ImageCache` | Presentation が保持する展開結果 |
| アプリ設定 | `AppSettings` | `app-settings.ron` に保存するアプリ全体の設定値 |
| 画像読み込み要求 | `ImageRequest` | パス・要求枠・閲覧世代・フレーム番号（書籍） |
| デコード済み画像 | `DecodedImage` | 寸法と非乗算画素列（UI 引き渡し前に BGRA 並べ替え） |
| 描画用画像 | `RenderImage` | GPUI 用の BGRA データ（Presentation のみが保持） |
| メッセージ | `Msg` | 操作（`ViewerCommand`）または完了通知（`BackgroundEvent`） |
| 副作用要求 / 実行器 | `Effect` / `EffectRunner` | Application が Infrastructure へ依頼する値とポート |
| 閲覧モデル | `Model` | Application の状態全体（`ViewerState` とは別） |
| 操作待ち | `Modal` | フォルダ選択中など他操作を止めている状態 |
| 画面用の値 | `ViewModel` | Presentation が読む読み取り専用の窓 |
| 一時状態のリセット判定 | `Reset` / `reset_for` | `ViewerCommand` ごとにシーク・音量・タブホバーを消す判定 |
| コマンド転送 | `forward` | 子 Entity の `ViewerCommand` を `Viewer::command` へ転送する補助関数 |
| 画面の枠 | `Frame` | `layout/mod.rs` の GPUI 非依存な矩形構造体 |
| 画像配置 | `Placement` | `image_pane/state.rs` のペイン配置範囲構造体 |
| タブストリップ | `tab_strip/` | タブ幅計算・ドラッグ・ツールチップ・プレビュー・描画モジュール |

## 命名規則

- 型は `ViewerState` / `ViewerService` / `ViewerCommand`、機能フォルダは `viewing/` を使用する。
- 設定は `Settings` に統一し、`Preferences` は使用しない。
- 見開き組は `DisplayUnit` / `display_units` で扱う（`ToLeft`＝右開き、`ToRight`＝左開き）。
- ドメインの型に `Page`・`Book`・`Pagination` を導入しない。「表紙」は書籍/先頭画像、「代表画像」は子フォルダカードの先頭画像と呼び分ける。
- `FolderContents` と `ImageList` を区別し、曖昧な `Listing`・`files` を業務モデル名にしない。
- 旧保存形式キー（`favorites`、`opened`、`opened_root`、`opened_branches`、`favorites_list`、`opened_list`、`spread_folders`、`spread`）と `MouseWheelUnit::Page` は互換性のため `persistence/dto.rs` 等にのみ残す。
- **ブックマーク**＝`bookmarks`、**ライブラリ**＝`roots`、**最近開いたフォルダ**＝`recent`、集合＝`Shelf`。「お気に入り」「指定フォルダ」は現行仕様では使わない。
- タブは `TabState`、選択中は `tab`、タブ列／非選択タブ集合は `Tabs`。フォルダ一覧の種別・中身は `Folder` で揃える。
- 画像パスを履歴へ書く操作は `record_image` と呼ぶ。
- `display` は表示要求の列に限り、閲覧世代と一覧世代を単に「世代」とは呼ばない。
- 全画面、最大化、画像表示を互いに置き換えない。
