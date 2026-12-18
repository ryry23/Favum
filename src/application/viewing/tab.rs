use super::ViewerState;
use crate::application::{
    browsing::{BrowserState, FolderContents},
    navigation::Navigation,
};
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::Arc,
};

#[derive(Default)]
pub(super) struct TabState {
    pub root: Option<PathBuf>,
    pub nav: Navigation,
    pub browser: BrowserState,
    pub viewer: ViewerState,
    pub document: Option<PathBuf>,
    pub frames: usize,
    pub expanded: HashSet<PathBuf>,
    pub collapse_on_arrival: bool,
}

impl TabState {
    pub fn folder(&self) -> Option<&PathBuf> {
        self.nav.history.current().map(|entry| &entry.folder)
    }
    pub fn toggle_branch(&mut self, path: PathBuf) {
        if !self.expanded.remove(&path) {
            self.expanded.insert(path);
        }
    }
    pub fn is_expanded_ancestor(&self, target: &Path) -> bool {
        self.expanded.contains(target)
            && self
                .folder()
                .is_some_and(|current| current != target && current.starts_with(target))
    }
    pub fn reset_root(&mut self, root: PathBuf) {
        if self.root.as_ref() != Some(&root) {
            self.expanded.clear();
        }
        self.root = Some(root);
        self.browser.reset();
        self.nav.history = Default::default();
    }
    pub fn arrive(&mut self, folder: PathBuf, contents: FolderContents) {
        if let Some(root) = &self.root {
            self.expanded.extend(
                folder
                    .ancestors()
                    .take_while(|p| p.starts_with(root))
                    .map(Path::to_owned),
            );
            if self.collapse_on_arrival {
                self.expanded.remove(&folder);
            }
        }
        self.browser.selection = self.nav.arrived(folder.clone(), &contents);
        self.browser.accept(self.browser.epoch, folder, contents);
        self.viewer = ViewerState::default();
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
        self.viewer = ViewerState {
            viewing: true,
            selected: Some(0),
            ..Default::default()
        };
        self.record_image();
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
        assert_eq!(a.folder().unwrap(), Path::new("root/ab/c"));
        assert!(a.is_expanded_ancestor(Path::new("root/ab")));
        assert!(a.is_expanded_ancestor(Path::new("root")));
        assert!(!a.is_expanded_ancestor(Path::new("root/a")));
        assert!(!a.is_expanded_ancestor(Path::new("root/ab/c")));
        a.toggle_branch("root/ab".into());
        assert!(!a.is_expanded_ancestor(Path::new("root/ab")));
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
        assert!(!b.expanded.contains(Path::new("root")));
        assert_eq!(b.browser.selection, None);
        assert_eq!(b.nav.offset, 0.);
        assert!(!b.viewer.viewing);
        assert_eq!(b.viewer.selected, None);
        assert_eq!(a.viewer.selected, Some(1));
    }
}
