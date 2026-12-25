# アーキテクチャ

## 目的と依存規則

Clean Architectureの依存性規則を適用する。Cargo workspace で `crates/favum-domain`、`crates/favum-application`、`crates/favum-infrastructure`、`crates/favum-presentation` の4クレートと、ルート `src/main.rs`（`favum` バイナリ）に分割している。表示にはGPUIを使用する。画面の変更、画像読み込み方式の変更、閲覧ルールの変更を別の場所で行えるようにする。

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

`src/main.rs` がViewerService、WorkerBackend、FileSettingsStoreを接続し、`WindowStateStore`（`infrastructure/window_state.rs`）経由でウィンドウ状態を復元・保存する。`build.rs` は Windows の配布EXEへ `assets/favum.ico` と、Common Controls 6.0 を要求するアプリケーションマニフェストを埋め込む。
`crates/favum-presentation/src/lib.rs` はルート `Viewer` の生成・コマンド振り分け・`poll_and_sync`・ルート組み立て（`forward` で子 Entity の `ViewerCommand` を転送）、`input.rs` は入力イベントの優先順位とハンドラ、`command_reset.rs` はコマンドごとの一時状態リセット判定（`Reset` / `reset_for`）、画像ペインの要求枠・表示単位・先読み要求・配置と描画（`image_pane/mod.rs`、状態と純粋判定は `image_pane/state.rs`）、シークバーの入力・描画（`seek_bar/mod.rs`、プレビュー描画は `seek_bar/preview.rs`）、RenderImageの寿命と先読みの実バイト上限（`image_cache/mod.rs`、テストは `image_cache/tests.rs`）、キー解決（`keymap/mod.rs`、テストは `keymap/tests.rs`）、純粋な矩形計算とシーク座標・ナビ余白（`layout.rs`）、色定数（`theme.rs`）、共通UIパーツ（`ui.rs`）、共通アイコン（`icons.rs`）、ナビ項目共通の純粋計算（`nav_item.rs`）を担当する。BGRAへの並べ替えはデコードしたスレッドで行う。同じ表示要求の再送はしない。Domain／Application／InfrastructureにGPUI型は導入しない。依存方向の回帰検査にも `gpui::` を追加する。

ワーカーの完了通知は容量1のasync-channelでまとめ、GPUIの非同期タスクから再描画を通知する。アイドル時の定周期ポーリングはしない。画像の保持対象から外れた際はGPUIの画像アトラスも解放する。先読みはCPU上のRenderImage準備までで、初描画時のGPU転送費用は比較計測で別に扱う。

BrowserState は子フォルダを先頭に含む一覧の選択位置を保持する。FolderContents が一覧位置を画像番号に変換し、ViewerState の画像移動・見開き・先読みには画像番号だけを使う。

サイドバーのツリーは `nav_tree/mod.rs`（行生成・表示範囲・追従・ツリー収集は `nav_tree/model.rs`、見出しバー・区切り線は `nav_tree/chrome.rs`）、サムネイル一覧は `browser/mod.rs`（状態・グリッド計算・空一覧表示は `browser/state.rs`）、サイドバーの見出し・項目は `sidebar/mod.rs`（状態とツールチップは `sidebar/state.rs`）、メニューは `menus/mod.rs`（共通部品は `menus/parts.rs`、ターゲットと高さ見積もりは `menus/target.rs`）、パンくずリストは `breadcrumb.rs`、タイトルバーは `title_bar.rs`、タブの幅計算・ドラッグ・ツールチップ判定は `tab_strip/metrics.rs`（プレビュー更新・タブボタン描画は `tab_strip/mod.rs`）、ホーム画面のストリップ状態と慣性計算は `home/strip.rs`（状態と定数は `home/state.rs`、描画は `home/mod.rs`）、ウィンドウ操作は `window.rs` に置く。サイドバーは見えている行の近くだけ描く。ナビ開閉の保存形は `application/settings/nav.rs`。ウィンドウ状態の保存・復元は起動処理が担当する。

ImageCacheは読み込み要求（current）と画面に確定済みの要求（displayed）を分離する。presentで最新の表示単位の全件成功／失敗を確認して、要求と配置比率を一括確定する。ViewerState::neighborsで循環する前後各5組を移動方向優先で列挙する。prepare_viewは表示中の旧組と現在を重複なく計上し、実データと未取得分の最大サイズの合計が1GiB以内に収まる組だけを要求する。表示を離れた画像のGPUアトラスは解放し、範囲内のCPUバッファを再利用する。旧組を再要求しない。これにより途中の組の完了が最新の選択を上書きせず、読み込み中の配置も変わらない。フォルダ世代変更・画像を閉じる操作では保持を解除する。ウィンドウサイズが変わった要求は、描画前に `ImageCache::resolve` で同じパス・同じ世代の保持済みキーへ置き換える。置き換えは、展開結果の幅と高さが要求枠の各辺より2px以上小さい元寸法の画像か、展開結果の長辺が新しい枠に必要な長辺の1.5倍以内の縮小済み画像に限る。未取得の予約は要求枠の幅×高さ×4バイト。Applicationの要求キーと採否判定は変えない。

## 境界と処理の流れ

### 表示と移動

Presentationは入力を `ViewerCommand::Next`、`Previous`、`Seek`、`SetDisplayMode` などに変換する。Applicationが現在の状態に操作を適用し、Domainが表示単位を決める。シークは表示単位の先頭へ合わせ、端では止め、通常送りの循環とは別に扱う。

Domainは表紙・縦長の組み合わせと表示単位の循環移動を扱う。Applicationは画像表示中の移動と順方向の先読みに同じ循環規則を使い、一覧の選択は端で止める。Presentationは表示単位の左右の配置を決める。見開き（右開き）は先の画像を右、見開き（左開き）は先の画像を左に置く。組の範囲は同じ。

ウィンドウの最大化、ポップアップ、ホイール微小入力の蓄積、DPI、表示サイズはPresentation側の責務。ウィンドウ状態をドメインに持ち込まない。

ViewerStateは表示単位の判定に使ったImageMetadataを現在のフォルダについて保持する。Presentationはこの寸法から見開きの最終配置を計算し、テクスチャの取得状況を配置条件にしない。フォルダ変更時に寸法もリセットし、古い世代の結果は採用しない。

### バックグラウンド処理

- タブプレビューは表示・先読みの Queue と独立したワーカー1本で処理する。待機枠は1件で、新しい要求または取り消しで上書きする。起点は対象タブから取得し、通常と同じパス検査、画像・書籍のデコード、BGRA変換を通す。実行中の処理は強制中断しない。ViewerService は poll で最新の要求IDだけを受理し、Viewer は表示を終えた画像を window.drop_image で解放する。

`BackgroundPort` は非同期I/Oの窓口。フォルダ取得・ヘッダー取得・画像要求・フォルダ選択を受け付け、`BackgroundEvent` で結果を返す。現段階ではキューと完了通知を一つのアダプターに集約し、汎用イベントバスは導入しない。独立した実装が必要になった場合に能力別ポートへ分割する。

Applicationが「何をいつ要求するか」と「どの結果を採用するか」を決める。Infrastructureがスレッド、チャネル、待機キュー、ファイルI/Oを扱う。完了時の通知はComposition Rootから注入したコールバックで行い、InfrastructureはGPUIのContextを保持しない。

- 画像結果は閲覧世代と現在の表示要求の両方を照合する。
- フォルダ内容は起点変更の世代を照合し、起点を開き直す前の結果を採用しない。子フォルダの代表画像は、同じ照合で先頭の画像パスだけを返す。ツリーの未走査ノードは子フォルダ名だけを返し、開いたフォルダの内容はそのまま使う。
- ヘッダー取得は閲覧世代を照合する。画像ごとの canonicalize はせず、フォルダ走査で検証済みのパスを2スレッドで分担する。不要になった処理はファイル境界で中断し、どちらかが中断したら結果は返さない。
- 表示用と先読み用の区別はApplicationが決める。ViewerService::request_images が未取得の要求を現在の表示単位（一覧では表示中のサムネイル）とそれ以外に分け、`replace_images(display, prefetch)` で渡す。Infrastructureは区別に従って実行するだけで、どれが現在かは判断しない。
- デコードはコア数に合わせ2〜4本のワーカーが1つのQueueを共有する。表示用を先に取り出し、先読み用は表示用が空で、かつ実行中の先読みがないときだけ取り出す。これにより表示要求が待つのは最大でも実行中の1件になる。結果チャネルは表示用・先読み用とも容量2で、未回収の先読み結果が表示結果の送信を止めない。テストのワーカー数は2本に固定する。
- Queueは実行中と結果未回収のImageRequestを集合で管理する。キューからの取り出しと集合への登録は同じロック内で行い、replace_imagesは集合にある要求と、両方の入力をまたいだ重複を除外する。成功・失敗ともpollで引き渡す時に登録解除し、世代不一致でスキップする要求はワーカーで解除する。デコード中や結果送信中にキューのロックを保持しない。
- ワーカー破棄時に待機を解除する。実行中のファイルI/Oを強制中断するものではない。

### 画像とキャッシュ

サムネイルは起点の検証後に元画像からデコードする。保持先はメモリに限る。

`infrastructure/imaging` は要求枠を受け取り、ヘッダーの縦横から枠に収まる長辺を決めてから展開する。JPEGの縮小展開は `jpeg-decoder` のままにする。1/2〜1/8の倍率と縮小後の割り当て上限がこの実装に合わせてあり、SIMD付きの別デコーダーへ替えると寸法と失敗条件が変わる。縮小は `fast_image_resize`、それ以外と縮小しない場合は `image` を使う。PNGと一部のBMPは行を読みながら縮小する。`infrastructure/document`（`mod.rs` で振り分けと `header`、`epub.rs`、`archive.rs`、`pdf.rs`）はEPUB・ZIP/CBZ・PDFのフレームを同じ `DecodedImage` に変換する。`infrastructure/playback`（`mod.rs` に `MediaPlayer` とコマンドスレッド、`state.rs` に `Playback`、`reader.rs` に Source Reader、`audio.rs` に WASAPI 音声出力、`mf.rs` に Media Foundation 補助、`sync.rs` に音声サンプルの時刻合わせ、`engine.rs` / `fallback.rs` に環境別 `Engine`、`cover.rs` に音声カバー画像抽出）は Media Foundation と音声出力で、いま見ている1件の動画または音声だけを再生する。音量は同じ再生スレッドで変え、値はアプリ設定へ書く。PDFの描画は `hayro` を使う。Applicationの要求はパス、要求枠、閲覧世代、書籍のときはフレーム番号で区別し、展開方法は知らない。割り当て上限と辺の上限は画像の経路で共通にする。JPEGの縮小展開は、割り当て上限を縮小後の幅×高さ×チャンネル数で見る。元の画素数が上限を超える8bitのグレースケールとRGBは全画素展開へ戻さず、縮小後も上限を超えるときだけ失敗する。

## 保存と検証

設定は `viewer-data/app-settings.ron`、ウィンドウ状態は `viewer-data/window.ron` に保存する。以前の `viewer-data-gpui/` は、新しいフォルダが無いとき一度だけ移す。旧形式の spread_folders は最後のフォルダからアプリ共通の表示モードに変換する。読み込みの現行仕様は [LOADING.md](LOADING.md)。検証は [TESTING.md](TESTING.md) を参照。ビルドプロファイルは開発用（`dev`: `debug = "line-tables-only"`）、ローカル確認用（`release-fast`: `release` 継承、`lto = false`、`codegen-units = 16`）、リリース配布用（`release`: `opt-level = "s"`、`strip = true`、`lto = "fat"`、`codegen-units = 1`）の3区分とする。`image`、`jpeg-decoder`、`fast_image_resize`、`png` は `dev`・`release`（および継承元の `release-fast`）すべてで `opt-level = 3`。`panic = "abort"` は使わない。

## フォルダ移動

- Domain の navigation が起点とパス構成要素の照合、履歴の現在位置、戻る・進む・分岐を扱う。
- Application の Navigation は移動要求と履歴の復元を管理する。移動の開始、訪問結果の採用、世代の切り替え、読み込みの中断は `viewing/visit/mod.rs`。ViewerService はボタン・キー・マウスに共通の可否判定を提供し、最新の移動要求が成功してから一覧・設定・読み込み世代を更新する。ツリー走査の世代も更新して、移動前の走査結果による上書きを防ぐ。
- Infrastructure は BackgroundPort 経由で実パスを検証し、移動先の一覧を取得する。画像デコード時に起点を検証する。見開きのヘッダーは、フォルダ走査で検証済みのパスを読む。ファイル操作は別プロセスによる同時差し替えを隔離する仕組みではない。
- Presentation の title_bar.rs は Windows のウィンドウ操作領域と移動ボタンを描画する。browser.rs はスクロール量を渡し、復元時は現在の表示範囲に収める。フォルダ間の戻る・進むと、今のタブで開いたホームとの行き来はメモリ内のみで、再起動のスナップショットには含めない。一覧から開いた画像タブは、一覧へ戻る履歴を持たない。

## 一覧と画像タブ


表示モードと表紙の単独表示は ViewerService が共有し、画像移動・見開き・先読みの計算に渡す。読み込み制御、画像キャッシュ、サイドバー幅も共通。GPUI のスクロールハンドルや描画中の座標は Presentation に置く。移動要求IDと読み込み世代はアプリ内で共有する。選択を切り替えると旧タブの処理待ちを解除し、バックエンドの起点と要求世代を更新する。古い移動・フォルダ・メタデータ・画像の結果は破棄する。タブ再選択時は必要な画像を再要求する。

## 画面切り替え

Presentation は GPUI のウィンドウから全画面状態を取得し、タブごとには保存しない。通常表示中はツリーを共通で描画し、一覧のサムネイル取得は一覧に限る。画像表示中のシークバープレビューは同じ ImageCache に小さな要求枠で載せ、表示単位の先読みより先に残す。画像の配置と入力判定には同じ左端・上端を使う。動画と音声の前後移動は ViewerService が同じタブのパスを差し替え、移動先の世代とパスが一致する準備完了通知で再生状態を引き継ぐ。Presentation は世代とフレーム番号の組で映像を識別する。Presentation の layout でフッターとトラックを計算し、描画・入力・プレビューで共有する。全画面以外では表示中のフッターを画像配置と読み込み要求の高さから除く。

## 閲覧タブ

ViewerService.model.tab に選択中の TabState、`background_tabs.rs` の Tabs に選択中以外のタブ（表示順）、選択中タブの位置（active）、選択履歴（mru）、背面で開く待ち行列を非公開フィールドとして保持する。ナビ開閉はタブではなく ViewerService が持ち、切り替え先にも同じ状態を使う。走査結果は `BrowserState::hand_over` で切り替え先に引き継ぎ、非表示タブには現在フォルダのスナップショットを残す。中クリックによる新規タブは直接対象の履歴から始める。履歴は画像パスを保持し、デコード結果は保持しない。フォルダ系の新規タブは、待ち行列の要求を表示上の仮タブとして Tabs に載せ、完了で同じ位置を本内容へ差し替える。失敗と仮タブを閉じた要求はタブを残さない。仮タブは保存しない。背面のフォルダ取得は通常移動と別の要求IDで管理し、起点変更時に待機中の要求を破棄する。

ViewerService（`viewing/service.rs`）は生成、保存、選択中タブの参照、コマンドの振り分けに限る（`Deref` / `DerefMut` は付けない）。ブックマーク・ライブラリ・最近開いたフォルダは `domain/shelf.rs` の `Shelf`（本棚）に保持する。要求 ID・一覧世代には `application/ids.rs` の newtype（`Epoch` / `VisitId` / `PreviewId` / `OpenId`）を使う。タブの添字補正・並べ替え・選択・閉じる・背面の待ち行列は `background_tabs.rs` の Tabs。`viewing/tabs/mod.rs`（テストは `tabs/tests.rs`）は suspend → Tabs の操作 → activate／reveal_current／save の段取りを持ち、タブプレビューの更新判定は `viewing/preview.rs` の `PreviewState::update`、タブ表示名は `tab.rs` の `TabState::label` に置く。移動の開始・採用・世代切り替え・中断は `viewing/visit/mod.rs`（テストは `visit/tests.rs`）。再起動時のスナップショットと復元は `restore.rs`。TabState の現在フォルダと画像表示の開始は `tab.rs`。いずれも `viewing/mod.rs` 配下の通常モジュール（`#[path]` 不使用）。
