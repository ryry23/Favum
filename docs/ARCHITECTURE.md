# アーキテクチャ

## 目的と依存規則

単一Rustクレート内でClean Architectureの依存性規則を適用する。画面の変更、画像読み込み方式の変更、閲覧ルールの変更を別の場所で行えるようにする。

```text
Presentation ──→ Application ──→ Domain
                       ↑
Infrastructure ────────┘

main.rs：具体的な実装を生成して接続するComposition Root
```

- Domainは外側のレイヤー、egui、画像ライブラリ、ファイル操作に依存しない。
- ApplicationはDomainと自ら定義するポートに依存する。GUI、ファイル形式、スレッド実装を知らない。
- InfrastructureはApplicationのポートを実装する。Presentationには依存しない。
- PresentationはApplicationの操作と読み取り用状態、Domainの語彙を使う。Infrastructureを直接呼ばない。
- モジュールは原則非公開。必要な型・操作だけを `pub(crate)` 等で公開する。複数クレートへの分割は現時点では行わない。

## 現在の構成

```text
src/
├── main.rs                         # 起動、依存の生成・接続、フォント取得
├── domain/
│   ├── image/                      # Image、ImageList、ImageMetadata
│   └── viewing/
│       └── display_unit.rs         # DisplayUnit、組み合わせ、前後移動
├── application/
│   ├── browsing/                   # フォルダ取得状態、古い結果の拒否
│   ├── loading/                    # 要求、RGBAデータ、要求の世代・可視範囲管理
│   ├── ports/                      # BackgroundPort、SettingsStore
│   ├── settings/                   # AppSettings、FolderSettings
│   └── viewing/
│       ├── service.rs              # ViewerCommandの実行、取得・保存の判断
│       ├── state.rs                # ViewerState、現在の表示単位
│       └── tests.rs                # 偽ポートを使った画面なしのテスト
├── infrastructure/
│   ├── filesystem/                 # フォルダ探索、起点の正規化
│   ├── imaging/                    # 形式判定、ヘッダー取得、EXIF、デコード
│   ├── cache/                      # サムネイルの保存・再利用・上限整理
│   ├── persistence/                # RON保存、旧設定の読込
│   └── background/                 # スレッド、チャネル、キュー、OS選択ダイアログ
└── presentation/
    ├── app.rs                      # フレーム処理の接続
    ├── browsing/
    │   ├── folder_tree.rs
    │   └── thumbnail_grid.rs
    ├── viewing/
    │   └── spread_layout.rs        # 見開きの画面上の矩形計算
    ├── menus/                      # 三本線、右クリックサブメニュー
    ├── input/
    │   └── wheel.rs                # キー・ホイール→ViewerCommand
    └── rendering/
        └── textures.rs             # RGBA→egui、GPUリソースの寿命
```

各ディレクトリの入口は `mod.rs`。同じ責務のコードが小さい場合は入口に置き、内容が増えた時に内部ファイルへ分ける。空の抽象化や用途のないディレクトリは作らない。

## 境界と処理の流れ

### 表示と移動

Presentationは入力を `ViewerCommand::Next`、`Previous`、`SetDisplayMode` などに変換する。Applicationが現在の状態に操作を適用し、Domainが表示単位を決める。

Domainは「先頭1枚を単独」「縦長が続いたら2枚」「先頭・末尾で止まる」を扱う。Presentationは返された表示単位を描画する。どの画像を組にするかと、左右どの位置に描くかは別の責務。

ウィンドウの最大化、ポップアップ、ホイール微小入力の蓄積、DPI、表示サイズはPresentation側の責務。ウィンドウ状態をドメインに持ち込まない。

ViewerStateは表示単位の判定に使ったImageMetadataを現在のフォルダについて保持する。Presentationはこの寸法から見開きの最終配置を計算し、テクスチャの取得状況を配置条件にしない。フォルダ変更時に寸法もリセットし、古い世代の結果は採用しない。

### バックグラウンド処理

`BackgroundPort` は非同期I/Oの窓口。フォルダ取得・ヘッダー取得・画像要求・フォルダ選択を受け付け、`BackgroundEvent` で結果を返す。現段階ではキューと完了通知を一つのアダプターに集約し、汎用イベントバスは導入しない。独立した実装が必要になった場合に能力別ポートへ分割する。

Applicationが「何をいつ要求するか」と「どの結果を採用するか」を決める。Infrastructureがスレッド、チャネル、待機キュー、ファイルI/Oを扱う。完了時の通知はComposition Rootから注入したコールバックで行い、InfrastructureはeguiのContextを保持しない。

- 画像結果は閲覧世代と現在の表示要求の両方を照合する。
- フォルダ内容は起点変更の世代を照合し、起点を開き直す前の結果を採用しない。
- ヘッダー取得は閲覧世代を照合する。不要になった処理はファイル境界で中断する。
- デコードは単一ワーカー、結果チャネルは容量4。待機要求を現在の要求で置き換える。
- Queueは実行中と結果未回収のImageRequestを集合で管理する。キューからの取り出しと集合への登録は同じロック内で行い、replace_imagesは集合にある要求と入力内の重複を除外する。成功・失敗ともpollで引き渡す時に登録解除し、世代不一致でスキップする要求はワーカーで解除する。デコード中や結果送信中にキューのロックを保持しない。
- ワーカー破棄時に待機を解除する。実行中のファイルI/Oを強制中断するものではない。

### 画像とキャッシュ

デコーダーは `DecodedImage { size, rgba }` を返す。非乗算RGBAでありeguiの型ではない。サムネイルのディスクキャッシュはInfrastructure、GPUテクスチャとその可視範囲管理はPresentationに置く。

ViewerServiceは現在の要求と状態を照合し、次の表示単位1組の先読み要求を作る。最大128MiBのRGBA換算予算を要求サイズから保守的に判定する。TextureCacheは現在＋次の要求を保持し、現在が成功または失敗で確定するまで先読みをキューへ送らない。LoadingCoordinatorの採用対象には現在＋次を含める。進んだ際は同じ要求キーのテクスチャを再利用する。フォルダ・サイズ・モード変更で不要になった要求は保持対象から外す。Infrastructureの単一ワーカーと既存の処理中断方針は維持する。

キャッシュ制限・デコード制限は従来仕様を維持する。見開き表示では最大2画像分の描画リソースが必要。これらの個別上限をプロセス全体のメモリ上限と説明しない。

先読み予算はApplicationの共通定数128MiBを使用する。寸法がある場合は縦横比に応じて予測し、TextureCacheは先読みの実RGBA合計をテクスチャ化前に検査する。予算で拒否した要求は現在の先読み対象から外れるまで再試行を抑制する。現在の表示対象への昇格時には拒否状態を解除する。

### 設定と互換性

Applicationがフォルダ移動・モード変更時に `SettingsStore::save` を呼ぶ。保存形式や旧形式の読み替えはInfrastructureの責務。

- アプリ設定：`viewer-data/app-settings.ron`。一時ファイルに書いた後、置き換える。
- 旧設定：新ファイルがない場合、従来の `viewer-data/settings.ron` 内の `settings` 値を読み込む。`spread_folders` が存在しない旧版も通常表示として読める。
- ウィンドウ位置・サイズ、egui状態：従来どおりeframeが `settings.ron` に保存する。
- 旧サムネイルキャッシュも再利用する。
- 保存の失敗はApplicationでエラーとして保持し、一覧画面で表示する。小さな設定ファイルの保存は現在同期処理。大規模化する場合に非同期保存ポートを検討する。

## 検証

- Domain：表紙、縦横混在、余り画像、前後移動と端の扱い。
- Application：偽のバックグラウンド・設定ポートを使い、フォルダ別設定、表示単位、キャンセル、古い結果の破棄を画面なしで検証。
- Infrastructure：デコード、破損画像、旧設定互換性。
- Presentation：ホイール入力の蓄積・抑制、キーからコマンドへの変換、メニュー、ダブルクリックの最大化／復元要求をeguiの画面なしフレームで検証。画像フィット・見開き配置は矩形の不変条件で検証する。
- `tests/architecture.rs`：レイヤー間の禁止依存をソース検査する回帰テスト。単一クレートのため、クレート単位の依存強制ではない。

すべての型をtrait化せず、外部I/Oの差し替えが必要な境界だけにtraitを置く。DIフレームワーク、汎用Repository、抽象Factoryは導入しない。

テスト用の `presentation/testing.rs` は `cfg(test)` のみで使用する。OSウィンドウやGPUを起動せず、時刻と入力を固定して実際のウィジェットを動かす。最大化要求の生成とOSによる実行を分け、後者は必要時の実画面確認に残す。検証範囲の選び方は [TESTING.md](TESTING.md) を参照。
