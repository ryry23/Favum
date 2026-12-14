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
`src/presentation/` は入力の優先順位と各部品の接続（mod.rs）、画像ペインの要求辺・表示単位・先読み要求・配置と描画（image_pane.rs）、RenderImageの寿命・BGRA変換・先読みの実バイト上限（image_cache.rs）、純粋な矩形計算（layout.rs）を担当する。Domain／Application／InfrastructureにGPUI型は導入しない。依存方向の回帰検査にも `gpui::` を追加する。

ワーカーの完了通知は容量1のasync-channelでまとめ、GPUIの非同期タスクから再描画を通知する。アイドル時の定周期ポーリングはしない。画像の保持対象から外れた際はGPUIの画像アトラスも解放する。先読みはCPU上のRenderImage準備までで、初描画時のGPU転送費用は比較計測で別に扱う。

BrowserState は子フォルダを先頭に含む一覧の選択位置を保持する。FolderContents が一覧位置を画像番号に変換し、ViewerState の画像移動・見開き・先読みには画像番号だけを使う。

一覧のツリー、表示行とスクロール位置は browser.rs、左ナビの見出しは sidebar.rs、メニューは menus.rs、タイトルバーは title_bar.rs、ウィンドウ操作は window.rs に置く。ウィンドウ状態の保存・復元は起動処理が担当する。

ImageCacheは読み込み要求（current）と画面に確定済みの要求（displayed）を分離する。presentで最新の表示単位の全件成功／失敗を確認して、要求と配置比率を一括確定する。ViewerState::neighborsで循環する前後各5組を移動方向優先で列挙する。prepare_viewは表示中の旧組と現在を重複なく計上し、実データと未取得分の最大サイズの合計が1GiB以内に収まる組だけを要求する。表示を離れた画像のGPUアトラスは解放し、範囲内のCPUバッファを再利用する。旧組を再要求しない。これにより途中の組の完了が最新の選択を上書きせず、読み込み中の配置も変わらない。フォルダ世代変更・画像を閉じる操作では保持を解除する。ウィンドウサイズが変わった要求は、描画前に `ImageCache::resolve` で同じパス・同じ世代の保持済みキーへ置き換える。置き換えは、展開結果が要求辺より2px以上小さい元寸法の画像か、要求辺が新しい要求辺の1.5倍以内の縮小済み画像に限る。Applicationの要求キーと採否判定は変えない。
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
- 表示用と先読み用の区別はApplicationが決める。ViewerService::request_images が未取得の要求を現在の表示単位（一覧では表示中のサムネイル）とそれ以外に分け、`replace_images(display, prefetch)` で渡す。Infrastructureは区別に従って実行するだけで、どれが現在かは判断しない。
- デコードは2本のワーカーが1つのQueueを共有する。表示用を先に取り出し、先読み用は表示用が空で、かつ実行中の先読みがないときだけ取り出す。これにより表示要求が待つのは最大でも実行中の1件になる。結果チャネルは表示用・先読み用とも容量2で、未回収の先読み結果が表示結果の送信を止めない。
- Queueは実行中と結果未回収のImageRequestを集合で管理する。キューからの取り出しと集合への登録は同じロック内で行い、replace_imagesは集合にある要求と、両方の入力をまたいだ重複を除外する。成功・失敗ともpollで引き渡す時に登録解除し、世代不一致でスキップする要求はワーカーで解除する。デコード中や結果送信中にキューのロックを保持しない。
- ワーカー破棄時に待機を解除する。実行中のファイルI/Oを強制中断するものではない。

### 画像とキャッシュ

サムネイルは起点の検証後に元画像からデコードする。保持先はメモリに限る。

`infrastructure/imaging` は要求辺を受け取り、JPEGの縮小展開に `jpeg-decoder` を、それ以外と縮小しない場合に `image` を使う。どちらの経路も同じ `DecodedImage` を返し、Applicationの要求・キャッシュキーは展開方法を区別しない。割り当て上限と辺の上限は両経路で共通にする。

## 保存と検証

設定は `viewer-data/app-settings.ron`、ウィンドウ状態は `viewer-data/window.ron` に保存する。以前の `viewer-data-gpui/` は、新しいフォルダが無いとき一度だけ移す。旧形式の spread_folders は最後のフォルダからアプリ共通の表示モードに変換する。検証は [TESTING.md](TESTING.md) を参照。

## フォルダ移動

- Domain の navigation が起点とパス構成要素の照合、履歴の現在位置、戻る・進む・分岐を扱う。
- Application の Navigation は移動要求と履歴の復元を管理する。移動の開始、訪問結果の採用、世代の切り替え、読み込みの中断は `viewing/visit.rs`。ViewerService はボタン・キー・マウスに共通の可否判定を提供し、最新の移動要求が成功してから一覧・設定・読み込み世代を更新する。ツリー走査の世代も更新して、移動前の走査結果による上書きを防ぐ。
- Infrastructure は BackgroundPort 経由で実パスを検証し、移動先の一覧を取得する。画像デコードと見開き用メタデータ取得時にも起点を検証する。ファイル操作は別プロセスによる同時差し替えを隔離する仕組みではない。
- Presentation の title_bar.rs は Windows のウィンドウ操作領域と移動ボタンを描画する。browser.rs はスクロール量を渡し、復元時は現在の表示範囲に収める。履歴はメモリ内のみ。

## 一覧と画像タブ


表示モードは ViewerService が共有し、画像移動・見開き・先読みの計算に渡す。読み込み制御、画像キャッシュ、左ナビ幅も共通。GPUI のスクロールハンドルや描画中の座標は Presentation に置く。移動要求IDと読み込み世代はアプリ内で共有する。選択を切り替えると旧タブの処理待ちを解除し、バックエンドの起点と要求世代を更新する。古い移動・フォルダ・メタデータ・画像の結果は破棄する。タブ再選択時は必要な画像を再要求する。

## 画面切り替え

Presentation は GPUI のウィンドウから全画面状態を取得し、タブごとには保存しない。通常表示中はツリーを共通で描画し、サムネイル取得は一覧に限る。画像の配置と入力判定には同じ左端・上端を使う。

## 閲覧タブ

ViewerService.tab に選択中の TabState、BackgroundTabs にその他のタブを表示順で保持する。ツリー展開と走査結果を切り替え先に引き継ぎ、非表示タブには現在フォルダのスナップショットを残す。中クリックによる新規タブは直接対象の履歴から始める。履歴は画像パスを保持し、デコード結果は保持しない。背面のフォルダ取得は通常移動と別の要求IDで管理し、起点変更時に待機中の要求を破棄する。

ViewerService（`viewing/service.rs`）は生成、保存、選択中タブの参照、コマンドの振り分けに限る。タブの列は `background_tabs.rs` の BackgroundTabs。タブの入れ替え・選択・閉じる・背面の待ち行列は `tabs.rs`。再起動時のスナップショットと復元は `restore.rs`。TabState の現在フォルダと画像表示の開始は `tab.rs`。
