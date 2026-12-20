use pixhive_application::{error::ViewerError, viewing::TabKind};
use std::path::Path;

#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "Presentation の表示文言を text.rs へ寄せるまでテストからのみ参照している"
    )
)]
pub fn tab_label(kind: TabKind, path: Option<&Path>) -> String {
    if kind == TabKind::FavoritesList {
        return "お気に入り".into();
    }
    if kind == TabKind::OpenedList {
        return "フォルダ".into();
    }
    path.map(|p| {
        p.file_name()
            .unwrap_or(p.as_os_str())
            .to_string_lossy()
            .into_owned()
    })
    .unwrap_or_else(|| "一覧".into())
}

#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "Presentation の表示文言を text.rs へ寄せるまでテストからのみ参照している"
    )
)]
pub fn error_text(error: &ViewerError) -> String {
    match error {
        ViewerError::FolderUnavailable => "フォルダを開けません。".into(),
        ViewerError::LastFolderUnavailable => "前回のフォルダを開けません。".into(),
        ViewerError::FileUnavailable(None) => "ファイルを開けません。".into(),
        ViewerError::FileUnavailable(Some(detail)) => format!("ファイルを開けません: {detail}"),
        ViewerError::ImageUnreadable => "画像を読み込めません。".into(),
        ViewerError::NoImages => "このファイルには画像がありません。".into(),
        ViewerError::Protected => "このファイルは保護されています。".into(),
        ViewerError::PlaybackUnavailable => "再生できません。".into(),
        ViewerError::PlaybackUnsupportedEnvironment => "この環境では再生できません。".into(),
        ViewerError::AudioUnavailable => "音声を出力できません。".into(),
        ViewerError::SeekFailed => "再生位置を移動できません。".into(),
        ViewerError::ExplorerUnavailable(None) => "エクスプローラーを開けません。".into(),
        ViewerError::ExplorerUnavailable(Some(detail)) => {
            format!("エクスプローラーを開けません: {detail}")
        }
        ViewerError::ExplorerUnsupportedEnvironment => {
            "この環境ではエクスプローラーを開けません。".into()
        }
        ViewerError::KnownFolderUnavailable => "Windowsの場所を取得できません。".into(),
        ViewerError::SettingsLoad(detail) => format!("設定を読み込めません: {detail}"),
        ViewerError::SettingsSave(detail) => format!("設定を保存できません: {detail}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tab_label_formats_favorites_and_paths() {
        assert_eq!(tab_label(TabKind::FavoritesList, None), "お気に入り");
        assert_eq!(tab_label(TabKind::OpenedList, None), "フォルダ");
        assert_eq!(tab_label(TabKind::Folder, None), "一覧");
        assert_eq!(
            tab_label(TabKind::Folder, Some(Path::new("root/sub"))),
            "sub"
        );
        assert_eq!(
            tab_label(TabKind::Image, Some(Path::new("root/a.png"))),
            "a.png"
        );
    }

    #[test]
    fn error_text_matches_display() {
        for err in [
            ViewerError::FolderUnavailable,
            ViewerError::LastFolderUnavailable,
            ViewerError::FileUnavailable(None),
            ViewerError::FileUnavailable(Some("err".into())),
            ViewerError::ImageUnreadable,
            ViewerError::NoImages,
            ViewerError::Protected,
            ViewerError::PlaybackUnavailable,
            ViewerError::PlaybackUnsupportedEnvironment,
            ViewerError::AudioUnavailable,
            ViewerError::SeekFailed,
            ViewerError::ExplorerUnavailable(None),
            ViewerError::ExplorerUnavailable(Some("err".into())),
            ViewerError::ExplorerUnsupportedEnvironment,
            ViewerError::KnownFolderUnavailable,
            ViewerError::SettingsLoad("err".into()),
            ViewerError::SettingsSave("err".into()),
        ] {
            assert_eq!(error_text(&err), err.to_string());
        }
    }
}
