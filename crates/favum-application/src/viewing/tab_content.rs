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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tab_content_variants_are_mutually_exclusive() {
        let list = TabContent::default();
        assert!(!list.is_viewing());
        assert!(!list.is_home());
        assert!(list.viewer().is_none());

        let home = TabContent::Home;
        assert!(home.is_home());
        assert!(!home.is_viewing());

        let doc = TabContent::Document {
            path: PathBuf::from("a.pdf"),
            frames: 3,
            viewer: ViewerState::default(),
        };
        assert!(doc.is_viewing());
        assert_eq!(doc.document_path(), Some(&PathBuf::from("a.pdf")));
        assert!(doc.media_path().is_none());
        assert!(doc.viewer().is_some());

        let media = TabContent::Media {
            path: PathBuf::from("b.mp4"),
        };
        assert!(media.is_viewing());
        assert_eq!(media.media_path(), Some(&PathBuf::from("b.mp4")));
        assert!(media.viewer().is_none());
    }
}
