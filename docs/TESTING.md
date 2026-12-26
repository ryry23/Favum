# 検証方針

画面を操作しなくても判断できる動作は Rust テストに置き、実画面では描画と OS との接続を確認する。日常の合格線とコミット条件は `./verify.ps1 -Fast`（ドキュメントのみは `-Scope Docs`、リリース前は `-Scope All`）。新しいテスト用依存は追加しない。

開発ツール（Rust、リンカー、`fxc.exe`）は `./scripts/setup-toolchain.ps1` が gitignore 済み `toolchain/` へ置き、PATH は変えない。`verify.ps1` と `build.ps1` は実行中だけそのフォルダを使い、継承した `CARGO_TARGET_DIR` を外す。GitHub Actions ランナーのみワークフロー内の `rustup` を許す。

目次: [通常の手順](#通常の手順) / [画面なしで検証するもの](#画面なしで検証するもの) / [実画面に残す代表シナリオ](#実画面に残す代表シナリオ) / [配布](#配布) / [CI](#ci)

## 通常の手順

```powershell
./scripts/setup-toolchain.ps1
./verify.ps1 -PlanOnly      # 実行範囲を表示
./verify.ps1                # 整形・Clippy・テスト・依存方向・releaseビルド・差分検査
./verify.ps1 -Scope All     # 全件確認、リリース前
./verify.ps1 -SkipBuild     # 開発中の反復用（releaseビルドなし）
./verify.ps1 -Fast          # 開発中の高速反復用（devプロファイル、ビルドなし）
./verify.ps1 -ReleaseFast   # ローカル最適化検証用（lto=false、codegen-units=16）
./scripts/bench.ps1         # オフライン計測（#[ignore]、直列実行、-SaveBaseline / -Compare 対応）
./scripts/analyze-perf.ps1  # FAVUM_PERF=1 実行ログ（perf-*.jsonl）の集計
./scripts/prune-target.ps1  # 古いビルド成果物・検証ログの掃除（-DryRun 対応、verify.ps1 成功時に自動実行）
./build.ps1
```

| 区分 | プロファイル | 主な設定 | 用途 |
| --- | --- | --- | --- |
| 開発用 | `dev` | `debug = "line-tables-only"`、画像・文書処理クレート `opt-level = 3` | 日常開発・`./verify.ps1 -Fast`・`clippy` |
| ローカル確認用 | `release-fast` | `release` 継承、`lto = false`、`codegen-units = 16` | 最適化確認・非 `-Fast` 時のテスト・`./verify.ps1 -ReleaseFast`・`./scripts/bench.ps1` |
| リリース配布用 | `release` | `opt-level = "s"`、`strip = true`、`lto = "fat"`、`codegen-units = 1`、画像・文書処理クレート `opt-level = 3` | 配布ビルド・`./verify.ps1 -Scope All` の最終ビルド・`./build.ps1` |

`panic = "abort"` は使わず、画像・文書処理クレート群（`Cargo.toml`・[ARCHITECTURE.md](ARCHITECTURE.md) 参照）は全区分で `opt-level = 3` を維持する。

既定では HEAD との差分（ステージ済み・未ステージ・未追跡）を見る。コミット済み変更は `-BaseRef HEAD~1` 等で比較する。差分なし・未知のファイルは全件確認する。

| 変更範囲 | Auto で実行する Rust テスト | 実画面確認（リリース前または明示依頼時） |
| --- | --- | --- |
| ドキュメントのみ | なし | 不要 |
| Presentation のみ | Presentation＋依存方向 | 入力判定だけなら不要。見た目・描画・OS連携変更時は対象操作 |
| Infrastructure のみ | Infrastructure＋Application＋依存方向 | ダイアログ・スレッド通知など実環境接続変更時 |
| Domain・Application・起動処理・依存・スクリプト・複数層 | 全件 | 見た目・OS連携に影響する場合 |

- 実画面確認はコミット条件に含めない。未実施なら未検証項目として報告する。
- 成功時は範囲・Rust テスト件数・ビルド有無・所要時間・ログ保存先（`target/verification/日時/` と `summary.json`）だけ表示する。失敗時は末尾 25 行とエラーを表示し終了コード 1 を返す。Rust テスト 0 件は成功扱いにしない。範囲選択自体も `scripts/test-verification-plan.ps1` の 10 ケースで確認する。
- 実行中の `Favum.exe` が実装・ビルドの阻害になる場合はタスクキルしてよい。

## 画面なしで検証するもの

- **Domain**：画像の組み合わせと前後移動。
- **Application**：偽ポート（`viewing/harness.rs`）で状態遷移、設定、古い結果破棄、ポート呼び出し順序・保存回数を検証。シナリオは実装の隣と `viewing/tests/` に配置し、`picking` 許可表・エラー文言・`TabKind` ごとの操作・フォルダクリック再利用・タブ追加/仮タブ/閉じる/最後のホームタブ/起動復元を固定する。
- **Infrastructure**：画像デコード、破損データ、設定互換性、エラー文言、Explorer 引数の組み立て。代表画像の先頭一致・見開きヘッダーの順保持も固定する。
- **Presentation**：表示行、見開き配置、同時切替、画像キャッシュ再利用と上限、要求枠の丸め、シークバー座標と見開き方向、下端 10px 除外、全画面維持、狭幅トラック、`keymap/` のキー割り当て表、ウィンドウ移動の 5 論理px 判定。
- **依存方向**：`crates/favum-domain/tests/architecture.rs` で層境界と `gpui::` 禁止を検査（検出器自己テスト含む）。

## 実画面に残す代表シナリオ

リリース前または明示依頼時に確認する（コミット条件には含めない）。

1. **未選択起動・メニュー**：未選択で起動 → ハンバーガーメニュー → フォルダ選択／キャンセル。日本語と空画面を確認。
2. **一覧・基本オープン**：子フォルダ、EPUB/PDF/ZIP/CBZ、動画・音声、画像、`.exe` を確認。子フォルダは代表画像表示。画像・書籍・動画・音声は同じタブで開き `Esc` で一覧復帰。動画・音声は**一覧からの前面オープンで準備完了後に自動再生**（保存位置があれば再開）、再生ボタン・画面クリック・`Space` で切替、前後移動の端・自動送り・音量スライダー・ミュート復帰を確認。`.exe` はシングルクリック選択のみ・ダブルクリック起動。
3. **リロード**：全画面でない一覧で `F5` を押し、直下だけ更新されスクロール・履歴が残ること。
4. **表示モード・全画面・シークバー**：1枚／見開き（右開き）／見開き（左開き）の切替、右開きのみ左右キー反転、ホイールは下で次、シークバー移動とホバープレビュー、画像タブ番号なし、`F` で全画面、下部ホバーで浮きシークバー、表示領域ダブルクリック最大化（バー帯では無効）。
5. **最大化・リサイズ・ドラッグ移動**：サイドバー右かつフッター上の左ドラッグ（5 論理px 以上）でウィンドウ移動（最大化中は復元後）。5 論理px 未満では画像・書籍は無動作、動画・音声は再生切替。全画面・バー・メニュー・一覧・ホーム・サイドバー・タイトルバーでは発火しない。
6. **復元・終了保護**：一覧開き・新しいタブ開き・別ライブラリのタブを開いて終了 → 再起動で復元。一覧開きは一覧復帰可、新しいタブ開きは戻る履歴なし。動画・音声はタブと選択のみ復元。最後の非ホームタブを閉じるとホームになり、最後のホームタブは閉じない。
7. **サイドバー・タブ操作**：別直下を展開すると先の直下が閉じる。**非選択で閉じたフォルダ名のクリックで展開し、選択中クリックで開閉が切り替わる**。「＋」でホームタブが右端に増え前面になる。仮タブでクリック直後にタブ列が増える。タブプレビューの 400ms ホバー表示と移動・切替・クローズ時の消去。幅 44px 未満の `×` 非表示。

## 配布

- `./scripts/write-third-party-licenses.ps1` は Windows x64 の MSVC/GNU 通常依存を `THIRD_PARTY_LICENSES.txt` に出力する（`-Check` で差異検出）。リリースビルドはコンパイル前に再生成し、`./scripts/package-release.ps1` は EXE 埋め込み本文との一致を検査してから ZIP を作る。
- `.github/workflows/release.yml` を含むコミットにタグを付けて push するとテストとリリースビルドが走り、GitHub Releases に `Favum.zip`（Windows x64）、Actions に `Favum-Windows-x64`（30日）を出力する。ZIP には `Favum.exe` と空の `viewer-data/` のみ入れる。`contents: write` が必要。

## CI

- `.github/workflows/ci.yml` は全ブランチへの push と `workflow_dispatch` で `windows-2022` 上に `./verify.ps1 -Scope Auto -Fast` を実行する（PR トリガーなし。PR の自動マージはブランチ push 時のチェック結果を参照する）。`Swatinem/rust-cache` でキャッシュ共有（`ci.yml` と `release.yml` でキー分離）、同一ブランチの古い実行はキャンセルする。LTO 込みの release ビルドはタグ push 時の `release.yml` で行う。
- `.github/workflows/deny.yml` は依存・`deny.toml` 変更時の push、週次スケジュール、`workflow_dispatch` で `cargo-deny`（`check advisories sources`）を実行する。設定は `deny.toml`（既知脆弱性・yank 警告、crates.io 以外のレジストリ・Git 依存の禁止）。
- `.github/dependabot.yml` は `cargo` と `github-actions` の更新を週次で確認する（通常更新にはクールダウン期間を設定。セキュリティ更新は対象外）。
