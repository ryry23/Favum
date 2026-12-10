use crate::domain::viewing::DisplayMode;
use std::{collections::HashMap, path::PathBuf};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct FolderSettings {
    pub display_mode: DisplayMode,
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct AppSettings {
    pub root: Option<PathBuf>,
    pub folder: Option<PathBuf>,
    pub folders: HashMap<PathBuf, FolderSettings>,
}
impl AppSettings {
    pub fn display_mode(&self) -> DisplayMode {
        self.folder
            .as_ref()
            .and_then(|p| self.folders.get(p))
            .map(|s| s.display_mode)
            .unwrap_or_default()
    }
}
