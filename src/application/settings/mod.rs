use crate::domain::viewing::DisplayMode;
use std::path::PathBuf;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct AppSettings {
    pub tabs: Option<Vec<SavedTab>>,
    pub active: usize,
    pub favorites: Vec<PathBuf>,
    pub opened: Vec<PathBuf>,
    pub recent: Vec<PathBuf>,
    pub root: Option<PathBuf>,
    pub folder: Option<PathBuf>,
    pub display_mode: DisplayMode,
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct SavedTab {
    pub folder: PathBuf,
    pub image: Option<PathBuf>,
    pub selection: Option<PathBuf>,
    pub offset: u32,
    pub from_list: bool,
    pub root: Option<PathBuf>,
}
