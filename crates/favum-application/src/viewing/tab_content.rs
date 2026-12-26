use super::ViewerState;
use std::path::PathBuf;

#[derive(Default)]
pub enum TabContent {
    #[default]
    Folder,
    Home,
    Image(ViewerState),
    Document {
        path: PathBuf,
        frames: usize,
        viewer: ViewerState,
    },
    Media {
        path: PathBuf,
    },
}

impl TabContent {
    pub fn is_viewing(&self) -> bool {
        matches!(
            self,
            Self::Image(_) | Self::Document { .. } | Self::Media { .. }
        )
    }

    pub fn is_home(&self) -> bool {
        matches!(self, Self::Home)
    }

    pub fn document_path(&self) -> Option<&PathBuf> {
        match self {
            Self::Document { path, .. } => Some(path),
            _ => None,
        }
    }

    pub fn media_path(&self) -> Option<&PathBuf> {
        match self {
            Self::Media { path } => Some(path),
            _ => None,
        }
    }

    pub fn viewer(&self) -> Option<&ViewerState> {
        match self {
            Self::Image(v) | Self::Document { viewer: v, .. } => Some(v),
            _ => None,
        }
    }

    pub fn viewer_mut(&mut self) -> Option<&mut ViewerState> {
        match self {
            Self::Image(v) | Self::Document { viewer: v, .. } => Some(v),
            _ => None,
        }
    }
}
