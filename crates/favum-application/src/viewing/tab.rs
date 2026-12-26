use super::{TabKind, ViewerState, tab_content::TabContent};
#[cfg(test)]
use crate::ports::TabPreviewTarget;
use crate::{
    browsing::{BrowserState, FolderContents},
    ids::OpenId,
    navigation::Navigation,
};
use std::{path::PathBuf, sync::Arc};

#[derive(Default)]
pub(super) enum HomeTrail {
    #[default]
    None,
    Resume(TabContent),
    Ahead,
}

#[derive(Default)]
pub(super) struct TabState {
    pub root: Option<PathBuf>,
    pub nav: Navigation,
    pub browser: BrowserState,
    pub content: TabContent,
    pub from_home: bool,
    pub pending_from_home: Option<bool>,
    pub home_trail: HomeTrail,
    pub pending_open: Option<OpenId>,
}

impl TabState {
    pub fn folder(&self) -> Option<&PathBuf> {
        self.nav.history.current().map(|entry| &entry.folder)
    }
    pub(super) fn is_placeholder(&self) -> bool {
        self.pending_open.is_some()
    }
    pub(super) fn placeholder(root: PathBuf, folder: PathBuf, id: OpenId) -> Self {
        let mut tab = Self {
            root: Some(root),
            pending_open: Some(id),
            ..Default::default()
        };
        tab.nav.history.commit(folder, None);
        tab
    }
    pub fn reset_root(&mut self, root: PathBuf) {
        self.content = TabContent::Folder;
        self.root = Some(root);
        self.browser.reset();
        self.nav.history = Default::default();
        self.home_trail = HomeTrail::None;
    }
    pub(super) fn clear_home_trail(&mut self) {
        self.home_trail = HomeTrail::None;
    }
    pub fn arrive(&mut self, folder: PathBuf, contents: FolderContents) {
        self.content = TabContent::Folder;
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
            TabContent::Folder | TabContent::Home => None,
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
        let path = image.path.clone();
        self.browser.selection = c.image_item(index);
        self.nav
            .history
            .remember(Some(path.clone()), self.nav.offset);
        self.nav.history.commit(folder, None);
        self.clear_home_trail();
        self.content = TabContent::Image(ViewerState {
            viewing: true,
            selected: Some(index),
            ..Default::default()
        });
        self.nav.history.record_image(path);
    }
    pub(super) fn show_document(&mut self, path: PathBuf, from_list: bool) {
        let Some(folder) = self.folder().cloned() else {
            return;
        };
        if from_list {
            let Some(contents) = self.current() else {
                return;
            };
            self.browser.selection = contents.index_of(&path);
            self.nav
                .history
                .remember(Some(path.clone()), self.nav.offset);
            self.nav.history.commit(folder, None);
            self.clear_home_trail();
        } else if self.current().is_none() {
            return;
        }
        self.nav.history.record_image(path.clone());
        self.content = TabContent::Document {
            path,
            frames: 0,
            viewer: ViewerState {
                viewing: true,
                selected: Some(0),
                ..Default::default()
            },
        };
    }
    pub(super) fn show_media(&mut self, path: PathBuf, from_list: bool) {
        let Some(folder) = self.folder().cloned() else {
            return;
        };
        if from_list {
            let Some(contents) = self.current() else {
                return;
            };
            self.browser.selection = contents.index_of(&path);
            self.nav
                .history
                .remember(Some(path.clone()), self.nav.offset);
            self.nav.history.commit(folder, None);
            self.clear_home_trail();
        } else if self.current().is_none() {
            return;
        }
        self.nav.history.record_image(path.clone());
        self.content = TabContent::Media { path };
    }
    pub(super) fn kind(&self) -> TabKind {
        match &self.content {
            TabContent::Home => TabKind::Home,
            TabContent::Folder => TabKind::Folder,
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
            TabContent::Image(viewer) => {
                let len = self.current()?.images.len();
                (len > 0).then_some((viewer.selected? + 1, len))
            }
            TabContent::Folder | TabContent::Home | TabContent::Media { .. } => None,
        }
    }
    pub(super) fn tip_path(&self) -> Option<&PathBuf> {
        match self.kind() {
            TabKind::Home => None,
            TabKind::Folder => self.folder(),
            _ => self.image(),
        }
    }
    pub(super) fn display_name(&self) -> Option<String> {
        let path = match self.kind() {
            TabKind::Home => return None,
            TabKind::Image | TabKind::Document | TabKind::Media => self.tip_path(),
            _ => self.folder(),
        };
        path.map(|p| {
            p.file_name()
                .unwrap_or(p.as_os_str())
                .to_string_lossy()
                .into_owned()
        })
    }
    pub(super) fn label(&self) -> String {
        if self.kind() == TabKind::Home {
            return "home".into();
        }
        self.display_name().unwrap_or_else(|| "list".into())
    }
    pub(super) fn preview_target_ref(
        &self,
    ) -> Option<(&std::path::Path, &std::path::Path, Option<u32>)> {
        let frame = match &self.content {
            TabContent::Image(_) if self.image().is_some() => None,
            TabContent::Document { frames, viewer, .. } => {
                if *frames == 0 && viewer.frames_settled {
                    return None;
                }
                Some(viewer.selected.unwrap_or(0) as u32)
            }
            _ => return None,
        };
        Some((self.root.as_deref()?, self.image()?.as_path(), frame))
    }
    #[cfg(test)]
    pub(super) fn preview_target(&self) -> Option<TabPreviewTarget> {
        let (root, path, frame) = self.preview_target_ref()?;
        Some(TabPreviewTarget {
            root: root.to_path_buf(),
            path: path.to_path_buf(),
            frame,
        })
    }
    pub(super) fn clear_open(&mut self) {
        self.content = TabContent::Folder;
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
                .target(favum_domain::navigation::Step::Back)
                .is_some()
        );
        assert!(
            b.nav
                .history
                .target(favum_domain::navigation::Step::Back)
                .is_none()
        );
        assert_eq!(b.browser.selection, None);
        assert_eq!(b.nav.offset, 0.);
        assert!(!b.content.is_viewing());
        assert_eq!(b.content.viewer().and_then(|v| v.selected), None);
        assert_eq!(a.content.viewer().and_then(|v| v.selected), Some(1));
    }
}
