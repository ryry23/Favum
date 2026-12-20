use super::{service::ViewerService, tab::TabState};
use crate::{navigation::Destination, settings::NavGroup};
use pixhive_domain::navigation::contains;
use std::path::{Path, PathBuf};

impl ViewerService {
    pub(super) fn can_explore(&self, path: &Path) -> bool {
        self.model
            .library
            .can_explore(self.root().map(PathBuf::as_path), path)
    }
    pub(super) fn root_for(&self, path: &Path) -> Option<PathBuf> {
        let mut best = self.root().filter(|root| contains(root, path));
        for opened in self.model.library.opened() {
            if contains(opened, path)
                && best.is_none_or(|current| {
                    opened.components().count() > current.components().count()
                })
            {
                best = Some(opened);
            }
        }
        best.cloned()
    }
    pub(super) fn remember_recent(&mut self, path: PathBuf) {
        self.model.library.remember_recent(path);
    }
    pub(super) fn add_favorite(&mut self, path: PathBuf) {
        if self.model.library.add_favorite(path) {
            self.model
                .nav
                .retain_known(self.model.library.favorites(), self.model.library.opened());
            self.save();
        }
    }
    pub(super) fn remove_favorite(&mut self, path: PathBuf) {
        if !self.model.library.remove_favorite(&path) {
            return;
        }
        self.model.nav.forget_origin(NavGroup::Favorites, &path);
        self.save();
    }
    pub(super) fn remove_opened(&mut self, path: PathBuf) {
        if !self.model.library.remove_opened(&path) {
            return;
        }
        self.model.nav.forget_origin(NavGroup::Opened, &path);
        let mut tab = self.tab_count();
        while tab > 0 {
            tab -= 1;
            if self.tab_at(tab).and_then(|state| state.root.as_ref()) == Some(&path) {
                self.close_tab(tab);
            }
        }
        if self.root().is_some_and(|root| {
            !self
                .model
                .library
                .opened()
                .iter()
                .any(|opened| opened == root)
        }) && self.folder().is_none()
        {
            self.model.tab.root = None;
        }
        self.save();
    }
    pub(super) fn open_nav(&mut self, path: PathBuf) {
        self.start(Destination::Root(path), None);
    }
    pub(super) fn toggle_nav(&mut self, group: NavGroup, path: PathBuf) {
        let Some(origin) = self.origin_in(group, &path) else {
            return;
        };
        self.model.nav.toggle(group, &origin, &path);
        self.save();
    }
    pub(super) fn origin_in(&self, group: NavGroup, path: &Path) -> Option<PathBuf> {
        match group {
            NavGroup::Favorites => self.model.library.favorite_origin(path),
            NavGroup::Opened => self.model.library.opened_origin(path),
        }
        .map(Path::to_path_buf)
    }
    pub(super) fn reveal_current(&mut self) {
        let Some(folder) = self.folder().cloned() else {
            return;
        };
        let Some(root) = self.model.tab.root.clone() else {
            return;
        };
        if self
            .model
            .library
            .favorites()
            .iter()
            .any(|favorite| favorite == &root)
        {
            self.model.nav.reveal(NavGroup::Favorites, &root, &folder);
        } else if self
            .model
            .library
            .opened()
            .iter()
            .any(|opened| opened == &root)
        {
            self.model.nav.reveal(NavGroup::Opened, &root, &folder);
        }
    }
    pub(super) fn open_favorites_index(&mut self) {
        if self.model.picking {
            return;
        }
        if self.tab_count() == 0 {
            self.model.tab = TabState {
                content: super::tab_content::TabContent::Favorites,
                ..Default::default()
            };
            self.activate();
            self.save();
            return;
        }
        if self.model.tab.content.is_favorites() {
            return;
        }
        let from_home = self.model.tab.content.is_home();
        self.suspend();
        self.model.tab.content = super::tab_content::TabContent::Favorites;
        self.model.tab.home_back = from_home;
        self.model.tab.browser.selection = None;
        self.activate();
        self.save();
    }
    pub(super) fn open_opened_index(&mut self) {
        if self.model.picking {
            return;
        }
        if self.tab_count() == 0 {
            self.model.tab = TabState {
                content: super::tab_content::TabContent::Opened,
                ..Default::default()
            };
            self.activate();
            self.save();
            return;
        }
        if self.model.tab.content.is_opened() {
            return;
        }
        let from_home = self.model.tab.content.is_home();
        self.suspend();
        self.model.tab.content = super::tab_content::TabContent::Opened;
        self.model.tab.home_back = from_home;
        self.model.tab.browser.selection = None;
        self.activate();
        self.save();
    }
    pub(super) fn align_opened(&mut self, requested: &Path, canonical: &Path) {
        self.model.library.align_opened(requested, canonical);
    }
    pub(super) fn open_registered(&mut self, path: PathBuf) {
        self.model.library.register_opened(path.clone());
        if self.root() == Some(&path) {
            if self.folder() != Some(&path) {
                self.go_to(path, None);
            } else {
                self.remember_recent(path);
                self.save();
            }
        } else {
            self.start(Destination::Root(path), None);
        }
    }
}
