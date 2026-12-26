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
pub(super) const TAB_HOME: &str = "ホーム";
pub(super) const TAB_LIST: &str = "一覧";
pub(super) const NAV_MENU: &str = "メニュー";
pub(super) const NAV_BACK: &str = "戻る（Alt + ←）";
pub(super) const NAV_FORWARD: &str = "進む（Alt + →）";
pub(super) const NAV_UP: &str = "親フォルダへ（Backspace）";
pub(super) const NEW_TAB: &str = "新しいタブ (Ctrl+T)";
pub(super) const VIEW_TILE: &str = "タイル表示";
pub(super) const VIEW_LIST: &str = "列スタイル";
pub(super) const LIST_META_EMPTY: &str = "—";
pub(super) const LIST_META_SEP: &str = " — ";

pub(super) fn audio_subtitle(artist: Option<&str>, album: Option<&str>) -> Option<String> {
    fn trim(value: Option<&str>) -> Option<&str> {
        value.map(str::trim).filter(|s| !s.is_empty())
    }
    match (trim(artist), trim(album)) {
        (Some(a), Some(b)) => Some(format!("{a}{LIST_META_SEP}{b}")),
        (Some(a), None) | (None, Some(a)) => Some(a.to_string()),
        (None, None) => None,
    }
}

// サイドバー
pub(super) const NAV_REVEAL_CURRENT: &str = "現在のフォルダへ移動";
pub(super) const NAV_COLLAPSE_ALL: &str = "すべて閉じる";

// ホーム・一覧
pub(super) const SECTION_BOOKMARKS: &str = "ブックマーク";
pub(super) const SECTION_LIBRARY: &str = "ライブラリ";
pub(super) const HOME_EMPTY_HINT: &str = "「フォルダを開く…」または Ctrl+O でライブラリを追加";
pub(super) const EMPTY_FOLDER: &str = "空のフォルダ";

// 画像・メディア表示
pub(super) const FOLDER_OPEN_FAILED: &str = "フォルダを開けません";
pub(super) const IMAGE_LOAD_FAILED: &str = "画像を読み込めません";
pub(super) const MEDIA_PLAY_FAILED: &str = "メディアを再生できません";
pub(super) const MEDIA_PREV: &str = "前へ";
pub(super) const MEDIA_NEXT: &str = "次へ";
pub(super) const MEDIA_PLAY: &str = "再生 (Space)";
pub(super) const MEDIA_PAUSE: &str = "一時停止 (Space)";
pub(super) const MEDIA_MUTE: &str = "ミュート (M)";
pub(super) const MEDIA_UNMUTE: &str = "ミュート解除 (M)";

pub(super) fn tab_label(kind: favum_application::viewing::TabKind, name: Option<String>) -> String {
    match kind {
        favum_application::viewing::TabKind::Home => TAB_HOME.into(),
        _ => name.unwrap_or_else(|| TAB_LIST.into()),
    }
}

pub(super) fn error_message(error: &favum_application::error::ViewerError) -> String {
    use favum_application::error::ViewerError;
    match error {
        ViewerError::FolderUnavailable => FOLDER_OPEN_FAILED.into(),
        ViewerError::LastFolderUnavailable => "前回のフォルダを開けません".into(),
        ViewerError::FileUnavailable(None) => "ファイルを開けません".into(),
        ViewerError::FileUnavailable(Some(detail)) => format!("ファイルを開けません: {detail}"),
        ViewerError::ImageUnreadable => IMAGE_LOAD_FAILED.into(),
        ViewerError::NoImages => "このファイルには画像がありません".into(),
        ViewerError::Protected => "このファイルは保護されています".into(),
        ViewerError::PlaybackUnavailable => "再生できません".into(),
        ViewerError::PlaybackUnsupportedEnvironment => "この環境では再生できません".into(),
        ViewerError::AudioUnavailable => "音声を出力できません".into(),
        ViewerError::SeekFailed => "再生位置を移動できません".into(),
        ViewerError::ExplorerUnavailable(None) => "エクスプローラを開けません".into(),
        ViewerError::ExplorerUnavailable(Some(detail)) => {
            format!("エクスプローラを開けません: {detail}")
        }
        ViewerError::ExplorerUnsupportedEnvironment => {
            "この環境ではエクスプローラを開けません".into()
        }
        ViewerError::ExecutableUnavailable(None) => "実行ファイルを起動できません".into(),
        ViewerError::ExecutableUnavailable(Some(detail)) => {
            format!("実行ファイルを起動できません: {detail}")
        }
        ViewerError::KnownFolderUnavailable => "Windowsの場所を取得できません".into(),
        ViewerError::SettingsLoad(detail) => format!("設定を読み込めません: {detail}"),
        ViewerError::SettingsSave(detail) => format!("設定を保存できません: {detail}"),
    }
}
