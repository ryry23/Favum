use std::fmt;

#[allow(dead_code)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ViewerError {
    FolderUnavailable,
    LastFolderUnavailable,
    FileUnavailable(Option<String>),
    ImageUnreadable,
    NoImages,
    Protected,
    PlaybackUnavailable,
    PlaybackUnsupportedEnvironment,
    AudioUnavailable,
    SeekFailed,
    ExplorerUnavailable(Option<String>),
    ExplorerUnsupportedEnvironment,
    KnownFolderUnavailable,
    SettingsLoad(String),
    SettingsSave(String),
}

impl fmt::Display for ViewerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::FolderUnavailable => f.write_str("フォルダを開けません。"),
            Self::LastFolderUnavailable => f.write_str("前回のフォルダを開けません。"),
            Self::FileUnavailable(None) => f.write_str("ファイルを開けません。"),
            Self::FileUnavailable(Some(detail)) => {
                write!(f, "ファイルを開けません: {detail}")
            }
            Self::ImageUnreadable => f.write_str("画像を読み込めません。"),
            Self::NoImages => f.write_str("このファイルには画像がありません。"),
            Self::Protected => f.write_str("このファイルは保護されています。"),
            Self::PlaybackUnavailable => f.write_str("再生できません。"),
            Self::PlaybackUnsupportedEnvironment => f.write_str("この環境では再生できません。"),
            Self::AudioUnavailable => f.write_str("音声を出力できません。"),
            Self::SeekFailed => f.write_str("再生位置を移動できません。"),
            Self::ExplorerUnavailable(None) => f.write_str("エクスプローラーを開けません。"),
            Self::ExplorerUnavailable(Some(detail)) => {
                write!(f, "エクスプローラーを開けません: {detail}")
            }
            Self::ExplorerUnsupportedEnvironment => {
                f.write_str("この環境ではエクスプローラーを開けません。")
            }
            Self::KnownFolderUnavailable => f.write_str("Windowsの場所を取得できません。"),
            Self::SettingsLoad(detail) => write!(f, "設定を読み込めません: {detail}"),
            Self::SettingsSave(detail) => write!(f, "設定を保存できません: {detail}"),
        }
    }
}
