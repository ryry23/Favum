use super::{TabKind, ViewerState, tab_content::TabContent};
use crate::{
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
    pub content: TabContent,
    pub home_back: bool,
}

impl TabState {
    pub fn folder(&self) -> Option<&PathBuf> {
        self.nav.history.current().map(|entry| &entry.folder)
    }
    pub fn reset_root(&mut self, root: PathBuf) {
        self.content = TabContent::List;
        self.home_back = false;
        self.root = Some(root);
        self.browser.reset();
        self.nav.history = Default::default();
    }
    pub fn arrive(&mut self, folder: PathBuf, contents: FolderContents) {
        self.content = TabContent::List;
        self.home_back = false;
        self.browser.selection = self.nav.arrived(folder.clone(), &contents);
        self.browser.accept(self.browser.epoch, folder, contents);
    }
    pub(super) fn current(&self) -> Option<&Arc<FolderContents>> {
        self.browser.contents.get(self.folder()?)
    }
    pub(super) fn image(&self) -> Option<&PathBuf> {
        match &self.content {
            TabContent::Document { path, .. } | TabContent::Media { path } => Some(path),
            TabContent::Image(viewer) => Some(&self.current()?.images.get(viewer.selected?)?.path),
            TabContent::List | TabContent::Home | TabContent::Favorites | TabContent::Opened => {
                None
            }
        }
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
        self.content = TabContent::Image(ViewerState {
            viewing: true,
            selected: Some(index),
            ..Default::default()
        });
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
        self.content = TabContent::Document {
            path,
            frames: 0,
            viewer: ViewerState {
                viewing: true,
                selected: Some(0),
                ..Default::default()
            },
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
        self.content = TabContent::Media { path };
        self.record_image();
    }
    pub(super) fn kind(&self) -> TabKind {
        match &self.content {
            TabContent::Home => TabKind::Home,
            TabContent::Favorites => TabKind::FavoritesList,
            TabContent::Opened => TabKind::OpenedList,
            TabContent::List => TabKind::Folder,
            TabContent::Document { .. } => TabKind::Document,
            TabContent::Media { .. } => TabKind::Media,
            TabContent::Image(_) if self.image().is_some() => TabKind::Image,
            TabContent::Image(_) => TabKind::Folder,
        }
    }
    pub(super) fn progress(&self) -> Option<(usize, usize)> {
        match &self.content {
            TabContent::Document { frames, viewer, .. } => {
                let selected = viewer.selected?;
                (*frames > 0).then_some((selected + 1, *frames))
            }
            TabContent::Image(viewer) => Some((viewer.selected? + 1, self.current()?.images.len())),
            TabContent::List
            | TabContent::Home
            | TabContent::Favorites
            | TabContent::Opened
            | TabContent::Media { .. } => None,
        }
    }
    pub(super) fn tip_path(&self) -> Option<&PathBuf> {
        match self.kind() {
            TabKind::Home | TabKind::FavoritesList | TabKind::OpenedList => None,
            TabKind::Folder => self.folder(),
            _ => self.image(),
        }
    }
    pub(super) fn label(&self) -> String {
        let path = match self.kind() {
            TabKind::Home => return "ホーム".into(),
            TabKind::FavoritesList => return "お気に入り".into(),
            TabKind::OpenedList => return "フォルダ".into(),
            TabKind::Image | TabKind::Document | TabKind::Media => self.tip_path(),
            _ => self.folder(),
        };
        path.map(|p| {
            p.file_name()
                .unwrap_or(p.as_os_str())
                .to_string_lossy()
                .into_owned()
        })
        .unwrap_or_else(|| "一覧".into())
    }
    pub(super) fn preview_target(&self) -> Option<TabPreviewTarget> {
        let frame = match &self.content {
            TabContent::Image(_) if self.image().is_some() => None,
            TabContent::Document { viewer, .. } => Some(viewer.selected.unwrap_or(0) as u32),
            _ => return None,
        };
        Some(TabPreviewTarget {
            root: self.root.clone()?,
            path: self.image()?.clone(),
            frame,
        })
    }
    pub(super) fn clear_open(&mut self) {
        self.content = TabContent::List;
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
        a.content = TabContent::Image(ViewerState {
            viewing: true,
            selected: Some(1),
            ..Default::default()
        });
        b.reset_root("other".into());
        b.arrive("other".into(), Default::default());
        assert_eq!(a.folder().unwrap(), std::path::Path::new("root/ab/c"));
        assert!(
            a.nav
                .history
                .target(pixhive_domain::navigation::Step::Back)
                .is_some()
        );
        assert!(
            b.nav
                .history
                .target(pixhive_domain::navigation::Step::Back)
                .is_none()
        );
        assert_eq!(b.browser.selection, None);
        assert_eq!(b.nav.offset, 0.);
        assert!(!b.content.is_viewing());
        assert_eq!(b.content.viewer().and_then(|v| v.selected), None);
        assert_eq!(a.content.viewer().and_then(|v| v.selected), Some(1));
    }
}
