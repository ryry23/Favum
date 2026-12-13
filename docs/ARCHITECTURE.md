# アーキテクチャ

## 目的と依存規則

Clean Architectureの依存性規則を適用する。表示にはGPUIを使用する。画面の変更、画像読み込み方式の変更、閲覧ルールの変更を別の場所で行えるようにする。

```text
Presentation ──→ Application ──→ Domain
                       ↑
Infrastructure ────────┘

main.rs：具体的な実装を生成して接続するComposition Root
```

- Domainは外側のレイヤー、GPUI、画像ライブラリ、ファイル操作に依存しない。
- ApplicationはDomainと自ら定義するポートに依存する。GUI、ファイル形式、スレッド実装を知らない。
- InfrastructureはApplicationのポートを実装する。Presentationには依存しない。
- PresentationはApplicationとDomainを参照し、Infrastructureを直接呼ばない。

## GPUIと起動処理

`src/main.rs` がViewerService、WorkerBackend、FileSettingsStoreを接続し、ウィンドウ状態を復元・保存する。
`src/presentation/` は入力と画面接続（mod.rs）、RenderImageの寿命・BGRA変換・先読みの実バイト上限（images.rs）、純粋な矩形計算（layout.rs）を担当する。Domain／Application／InfrastructureにGPUI型は導入しない。依存方向の回帰検査にも `gpui::` を追加する。

ワーカーの完了通知は容量1のasync-channelでまとめ、GPUIの非同期タスクから再描画を通知する。アイドル時の定周期ポーリングはしない。画像の保持対象から外れた際はGPUIの画像アトラスも解放する。先読みはCPU上のRenderImage準備までで、初描画時のGPU転送費用は比較計測で別に扱う。

BrowserState は子フォルダを先頭に含む一覧の選択位置を保持する。FolderContents が一覧位置を画像番号に変換し、ViewerState の画像移動・見開き・先読みには画像番号だけを使う。

一覧のツリー、表示行とスクロール位置は browser.rs、メニューは menus.rs に置く。ウィンドウ状態の保存・復元は起動処理が担当する。

GPUIのImagesは読み込み要求（current）と画面に確定済みの要求（displayed）を分離する。presentで最新の表示単位の全件成功／失敗を確認して、要求と配置比率を一括確定する。ViewerState::neighborsで循環する前後各5組を移動方向優先で列挙する。prepare_viewは表示中の旧組と現在を重複なく計上し、実データと未取得分の最大サイズの合計が1GiB以内に収まる組だけを要求する。表示を離れた画像のGPUアトラスは解放し、範囲内のCPUバッファを再利用する。旧組を再要求しない。これにより途中の組の完了が最新の選択を上書きせず、読み込み中の配置も変わらない。フォルダ世代変更・画像を閉じる操作では保持を解除する。
## 境界と処理の流れ

### 表示と移動

Presentationは入力を `ViewerCommand::Next`、`Previous`、`SetDisplayMode` などに変換する。Applicationが現在の状態に操作を適用し、Domainが表示単位を決める。

Domainは表紙・縦長の組み合わせと表示単位の循環移動を扱う。Applicationは画像表示中の移動と順方向の先読みに同じ循環規則を使い、一覧の選択は端で止める。Presentationは表示単位の左右の配置を決める。

ウィンドウの最大化、ポップアップ、ホイール微小入力の蓄積、DPI、表示サイズはPresentation側の責務。ウィンドウ状態をドメインに持ち込まない。

ViewerStateは表示単位の判定に使ったImageMetadataを現在のフォルダについて保持する。Presentationはこの寸法から見開きの最終配置を計算し、テクスチャの取得状況を配置条件にしない。フォルダ変更時に寸法もリセットし、古い世代の結果は採用しない。

### バックグラウンド処理

`BackgroundPort` は非同期I/Oの窓口。フォルダ取得・ヘッダー取得・画像要求・フォルダ選択を受け付け、`BackgroundEvent` で結果を返す。現段階ではキューと完了通知を一つのアダプターに集約し、汎用イベントバスは導入しない。独立した実装が必要になった場合に能力別ポートへ分割する。

Applicationが「何をいつ要求するか」と「どの結果を採用するか」を決める。Infrastructureがスレッド、チャネル、待機キュー、ファイルI/Oを扱う。完了時の通知はComposition Rootから注入したコールバックで行い、InfrastructureはGPUIのContextを保持しない。

- 画像結果は閲覧世代と現在の表示要求の両方を照合する。
- フォルダ内容は起点変更の世代を照合し、起点を開き直す前の結果を採用しない。
- ヘッダー取得は閲覧世代を照合する。不要になった処理はファイル境界で中断する。
- デコードは単一ワーカー、結果チャネルは容量4。待機要求を現在の要求で置き換える。
- Queueは実行中と結果未回収のImageRequestを集合で管理する。キューからの取り出しと集合への登録は同じロック内で行い、replace_imagesは集合にある要求と入力内の重複を除外する。成功・失敗ともpollで引き渡す時に登録解除し、世代不一致でスキップする要求はワーカーで解除する。デコード中や結果送信中にキューのロックを保持しない。
- ワーカー破棄時に待機を解除する。実行中のファイルI/Oを強制中断するものではない。

### 画像とキャッシュ
## 保存と検証

設定は `viewer-data-gpui/app-settings.ron`、ウィンドウ状態は `viewer-data-gpui/window.ron` に保存する。旧形式の spread_folders は最後のフォルダからアプリ共通の表示モードに変換する。検証は [TESTING.md](TESTING.md) を参照。

## フォルダ移動

- Domain の navigation が起点とパス構成要素の照合、履歴の現在位置、戻る・進む・分岐を扱う。
- Application の Navigation は移動要求と履歴の復元を管理する。ViewerService はボタン・キー・マウスに共通の可否判定を提供し、最新の移動要求が成功してから一覧・設定・読み込み世代を更新する。ツリー走査の世代も更新して、移動前の走査結果による上書きを防ぐ。
- Infrastructure は BackgroundPort 経由で実パスを検証し、移動先の一覧を取得する。画像デコードと見開き用メタデータ取得時にも起点を検証する。ファイル操作は別プロセスによる同時差し替えを隔離する仕組みではない。
- Presentation の title_bar.rs は Windows のウィンドウ操作領域と移動ボタンを描画する。browser.rs はスクロール量を渡し、復元時は現在の表示範囲に収める。履歴はメモリ内のみ。
