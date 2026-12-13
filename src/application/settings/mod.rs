use crate::domain::viewing::DisplayMode;
use std::path::PathBuf;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct AppSettings {
    pub root: Option<PathBuf>,
    pub folder: Option<PathBuf>,
    pub display_mode: DisplayMode,
}
