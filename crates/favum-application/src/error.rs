use std::fmt;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ViewerError {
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
    ExecutableUnavailable(Option<String>),
    KnownFolderUnavailable,
    SettingsLoad(String),
    SettingsSave(String),
}

impl fmt::Display for ViewerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::FolderUnavailable => f.write_str("folder unavailable"),
            Self::LastFolderUnavailable => f.write_str("last folder unavailable"),
            Self::FileUnavailable(None) => f.write_str("file unavailable"),
            Self::FileUnavailable(Some(detail)) => {
                write!(f, "file unavailable: {detail}")
            }
            Self::ImageUnreadable => f.write_str("image unreadable"),
            Self::NoImages => f.write_str("file contains no images"),
            Self::Protected => f.write_str("file is protected"),
            Self::PlaybackUnavailable => f.write_str("playback unavailable"),
            Self::PlaybackUnsupportedEnvironment => {
                f.write_str("playback unavailable on this platform")
            }
            Self::AudioUnavailable => f.write_str("audio unavailable"),
            Self::SeekFailed => f.write_str("seek failed"),
            Self::ExplorerUnavailable(None) => f.write_str("explorer unavailable"),
            Self::ExplorerUnavailable(Some(detail)) => {
                write!(f, "explorer unavailable: {detail}")
            }
            Self::ExplorerUnsupportedEnvironment => {
                f.write_str("explorer unavailable on this platform")
            }
            Self::ExecutableUnavailable(None) => f.write_str("executable unavailable"),
            Self::ExecutableUnavailable(Some(detail)) => {
                write!(f, "executable unavailable: {detail}")
            }
            Self::KnownFolderUnavailable => f.write_str("known folder unavailable"),
            Self::SettingsLoad(detail) => write!(f, "failed to load settings: {detail}"),
            Self::SettingsSave(detail) => write!(f, "failed to save settings: {detail}"),
        }
    }
}
