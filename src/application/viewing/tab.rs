use super::{TabKind, ViewerState};
use crate::application::{
    browsing::{BrowserState, FolderContents},
    navigation::Navigation,
    ports::TabPreviewTarget,
};
use std::{path::PathBuf, sync::Arc};

#[derive(Default)]
pub(super) struct TabState {
    pub root: Option<PathBuf>,
    pub nav: Navigation,
    pub browser: BrowserState,
    pub viewer: ViewerState,
    pub document: Option<PathBuf>,
    pub frames: usize,
    pub media: Option<PathBuf>,
    pub favorites_list: bool,
}

impl TabState {
    pub fn folder(&self) -> Option<&PathBuf> {
        self.nav.history.current().map(|entry| &entry.folder)
    }
    pub fn reset_root(&mut self, root: PathBuf) {
        self.favorites_list = false;
        self.root = Some(root);
        self.browser.reset();
        self.nav.history = Default::default();
    }
    pub fn arrive(&mut self, folder: PathBuf, contents: FolderContents) {
        self.favorites_list = false;
        self.browser.selection = self.nav.arrived(folder.clone(), &contents);
        self.browser.accept(self.browser.epoch, folder, contents);
        self.viewer = ViewerState::default();
        self.document = None;
        self.frames = 0;
        self.media = None;
    }
    pub(super) fn current(&self) -> Option<&Arc<FolderContents>> {
        self.browser.contents.get(self.folder()?)
    }
    pub(super) fn image(&self) -> Option<&PathBuf> {
        if self.viewer.viewing
            && let Some(path) = &self.document
        {
            return Some(path);
        }
        if self.viewer.viewing
            && let Some(path) = &self.media
        {
            return Some(path);
        }
        Some(&self.current()?.images.get(self.viewer.selected?)?.path)
    }
    pub(super) fn record_image(&mut self) {
        if let Some(path) = self.image().cloned() {
            self.nav.history.record_image(path);
        }
    }
    pub(super) fn view(&mut self, index: usize) {
        let Some(folder) = self.folder().cloned() else {
            return;
        };
        let Some(c) = self.current().cloned() else {
            return;
        };
        let Some(image) = c.images.get(index) else {
            return;
        };
        self.browser.selection = c.image_item(index);
        self.nav
            .history
            .remember(Some(image.path.clone()), self.nav.offset);
        self.nav.history.commit(folder, None);
        self.document = None;
        self.frames = 0;
        self.media = None;
        self.viewer = ViewerState {
            viewing: true,
            selected: Some(index),
            ..Default::default()
        };
        self.record_image();
    }
    pub(super) fn show_document(&mut self, path: PathBuf, from_list: bool) {
        let Some(folder) = self.folder().cloned() else {
            return;
        };
        let Some(contents) = self.current().cloned() else {
            return;
        };
        if from_list {
            self.browser.selection = contents.index_of(&path);
            self.nav
                .history
                .remember(Some(path.clone()), self.nav.offset);
            self.nav.history.commit(folder, None);
        }
        self.document = Some(path);
        self.frames = 0;
        self.media = None;
        self.viewer = ViewerState {
            viewing: true,
            selected: Some(0),
            ..Default::default()
        };
        self.record_image();
    }
    pub(super) fn show_media(&mut self, path: PathBuf, from_list: bool) {
        let Some(folder) = self.folder().cloned() else {
            return;
        };
        let Some(contents) = self.current().cloned() else {
            return;
        };
        if from_list {
            self.browser.selection = contents.index_of(&path);
            self.nav
                .history
                .remember(Some(path.clone()), self.nav.offset);
            self.nav.history.commit(folder, None);
        }
        self.document = None;
        self.frames = 0;
        self.media = Some(path);
        self.viewer = ViewerState {
            viewing: true,
            selected: Some(0),
            ..Default::default()
        };
        self.record_image();
    }
    pub(super) fn kind(&self) -> TabKind {
        if self.favorites_list {
            TabKind::FavoritesList
        } else if !self.viewer.viewing {
            TabKind::Folder
        } else if self.document.is_some() {
            TabKind::Document
        } else if self.media.is_some() {
            TabKind::Media
        } else if self.image().is_some() {
            TabKind::Image
        } else {
            TabKind::Folder
        }
    }
    pub(super) fn progress(&self) -> Option<(usize, usize)> {
        if self.document.is_some() {
            let selected = self.viewer.selected?;
            return (self.frames > 0).then_some((selected + 1, self.frames));
        }
        if self.media.is_some() {
            return None;
        }
        Some((self.viewer.selected? + 1, self.current()?.images.len()))
    }
    pub(super) fn tip_path(&self) -> Option<&PathBuf> {
        match self.kind() {
            TabKind::FavoritesList => None,
            TabKind::Folder => self.folder(),
            _ => self.image(),
        }
    }
    pub(super) fn preview_target(&self) -> Option<TabPreviewTarget> {
        let frame = match self.kind() {
            TabKind::Image => None,
            TabKind::Document => Some(self.viewer.selected.unwrap_or(0) as u32),
            _ => return None,
        };
        Some(TabPreviewTarget {
            root: self.root.clone()?,
            path: self.image()?.clone(),
            frame,
        })
    }
    pub(super) fn clear_open(&mut self) {
        self.document = None;
        self.frames = 0;
        self.media = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tabs_keep_independent_browsing_and_viewing_state() {
        let mut a = TabState::default();
        let mut b = TabState::default();
        a.reset_root("root".into());
        a.arrive("root".into(), Default::default());
        a.arrive("root/ab/c".into(), Default::default());
        a.nav.offset = 240.;
        a.browser.selection = Some(2);
        a.viewer.viewing = true;
        a.viewer.selected = Some(1);
        b.reset_root("other".into());
        b.arrive("other".into(), Default::default());
        assert_eq!(a.folder().unwrap(), std::path::Path::new("root/ab/c"));
        assert!(
            a.nav
                .history
                .target(crate::domain::navigation::Step::Back)
                .is_some()
        );
        assert!(
            b.nav
                .history
                .target(crate::domain::navigation::Step::Back)
                .is_none()
        );
        assert_eq!(b.browser.selection, None);
        assert_eq!(b.nav.offset, 0.);
        assert!(!b.viewer.viewing);
        assert_eq!(b.viewer.selected, None);
        assert_eq!(a.viewer.selected, Some(1));
    }
}
