//! UI 表示文言の単一の定義場所（`favum-presentation` 内）。
//! 表記ゆれ防止のため、画面に出す1文・1ラベル単位で管理する。

// 共通・メニュー
pub(super) const CLOSE: &str = "閉じる";
pub(super) const CLOSE_OTHER_TABS: &str = "他のタブを閉じる";
pub(super) const CLOSE_TABS_TO_RIGHT: &str = "右側のタブを閉じる";
pub(super) const OPEN: &str = "開く";
pub(super) const LAUNCH: &str = "起動";
pub(super) const OPEN_IN_NEW_TAB: &str = "新しいタブで開く";
pub(super) const REVEAL_IN_EXPLORER: &str = "エクスプローラで表示";
pub(super) const OPEN_IN_EXPLORER: &str = "エクスプローラで開く";
pub(super) const COLLAPSE: &str = "折りたたむ";
pub(super) const REMOVE_FROM_LIBRARY: &str = "一覧から外す";
pub(super) const BOOKMARK_ADD: &str = "ブックマークに追加";
pub(super) const BOOKMARK_REMOVE: &str = "ブックマークから外す";
pub(super) const BOOKMARK_ADD_SHORTCUT: &str = "ブックマークに追加 (Ctrl+D)";
pub(super) const BOOKMARK_REMOVE_SHORTCUT: &str = "ブックマークから外す (Ctrl+D)";
pub(super) const OPEN_FOLDER: &str = "フォルダを開く…";
pub(super) const RECENT_FOLDERS: &str = "最近のフォルダ";
pub(super) const SIDEBAR_SHOW: &str = "サイドバーを表示";
pub(super) const SIDEBAR_HIDE: &str = "サイドバーをたたむ";
pub(super) const DISPLAY_MODE: &str = "表示モード";
pub(super) const DISPLAY_SINGLE: &str = "1枚表示";
pub(super) const DISPLAY_TO_LEFT: &str = "見開き（右開き）";
pub(super) const DISPLAY_TO_RIGHT: &str = "見開き（左開き）";
pub(super) const SPREAD_COVER: &str = "表紙を単独表示";
pub(super) const FULLSCREEN: &str = "全画面";
pub(super) const EXIT_FULLSCREEN: &str = "全画面を解除";
pub(super) const BACK_TO_LIST: &str = "一覧に戻る";
pub(super) const LICENSES: &str = "ライセンス";
pub(super) const QUIT: &str = "終了";

// タイトルバー・ナビゲーション
pub(super) const NAV_MENU: &str = "メニュー";
pub(super) const NAV_BACK: &str = "戻る（Alt + ←）";
pub(super) const NAV_FORWARD: &str = "進む（Alt + →）";
pub(super) const NAV_UP: &str = "親フォルダへ（Backspace）";
pub(super) const NEW_TAB: &str = "新しいタブ (Ctrl+T)";

// サイドバー
pub(super) const NAV_REVEAL_CURRENT: &str = "現在のフォルダへ移動";
pub(super) const NAV_COLLAPSE_ALL: &str = "すべて閉じる";

// ホーム・一覧
pub(super) const SECTION_BOOKMARKS: &str = "ブックマーク";
pub(super) const SECTION_LIBRARY: &str = "ライブラリ";
pub(super) const HOME_EMPTY_HINT: &str = "「フォルダを開く…」または Ctrl+O でライブラリを追加";
pub(super) const EMPTY_FOLDER: &str = "空のフォルダ";

// 画像・メディア表示
pub(super) const IMAGE_LOAD_FAILED: &str = "画像を読み込めません";
pub(super) const MEDIA_PLAY_FAILED: &str = "メディアを再生できません";
pub(super) const MEDIA_PREV: &str = "前へ";
pub(super) const MEDIA_NEXT: &str = "次へ";
pub(super) const MEDIA_PLAY: &str = "再生 (Space)";
pub(super) const MEDIA_PAUSE: &str = "一時停止 (Space)";
pub(super) const MEDIA_MUTE: &str = "ミュート (M)";
pub(super) const MEDIA_UNMUTE: &str = "ミュート解除 (M)";
