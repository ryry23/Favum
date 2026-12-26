use super::{
    ViewerState, background_tabs::Tabs, media::MediaState, preview::PreviewState, restore::Restore,
    tab::TabState, tab_content::TabContent, tree::TreeCache,
};
use crate::{
    browsing::FolderContents, effect::Effects, error::ViewerError, ids::VisitId,
    loading::LoadingCoordinator, settings::NavExpand,
};
use favum_domain::{
    navigation::Step,
    shelf::Shelf,
    viewing::{Direction, DisplayMode, ListViewStyle},
};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

static EMPTY_VIEWER: ViewerState = ViewerState {
    selected: None,
    viewing: false,
    units: None,
    metadata_pending: false,
    frames_settled: false,
    metadata: Vec::new(),
};
static MEDIA_VIEWER: ViewerState = ViewerState {
    selected: Some(0),
    viewing: true,
    units: None,
    metadata_pending: false,
    frames_settled: false,
    metadata: Vec::new(),
};

pub struct Model {
    pub(super) shelf: Shelf,
    pub(super) nav: NavExpand,
    pub(super) tree: TreeCache,
    pub(super) tab: TabState,
    pub(super) background_tabs: Tabs,
    pub(super) restoring: Option<Restore>,
    pub(super) visit_id: VisitId,
    pub(super) display_mode: DisplayMode,
    pub(super) list_view_style: ListViewStyle,
    pub(super) spread_cover: bool,
    pub(super) sidebar_visible: bool,
    pub(super) thumbnail_edge: u32,
    pub(super) list_row_edge: u32,
    pub(super) picking: bool,
    pub(super) error: Option<ViewerError>,
    pub(super) loading: LoadingCoordinator,
    pub(super) media_state: MediaState,
    pub(super) preview: PreviewState,
    pub(super) effects: Effects,
}

impl Model {
    pub(super) fn state(&self) -> &ViewerState {
        match &self.tab.content {
            TabContent::Image(v) | TabContent::Document { viewer: v, .. } => v,
            TabContent::Media { .. } => &MEDIA_VIEWER,
            TabContent::Folder | TabContent::Home => &EMPTY_VIEWER,
        }
    }
    pub(super) fn state_mut(&mut self) -> &mut ViewerState {
        self.tab
            .content
            .viewer_mut()
            .expect("viewer state mut requires Image or Document tab content")
    }
    pub(super) fn folder(&self) -> Option<&PathBuf> {
        if self.tab.content.is_home() {
            None
        } else {
            self.tab.folder()
        }
    }
    pub(super) fn root(&self) -> Option<&PathBuf> {
        if self.tab.content.is_home() {
            None
        } else {
            self.tab.root.as_ref()
        }
    }
    pub(super) fn contents(&self, folder: &Path) -> Option<Arc<FolderContents>> {
        self.tab.browser.contents.get(folder).cloned()
    }
    pub(super) fn current_contents(&self) -> Option<Arc<FolderContents>> {
        self.folder().and_then(|p| self.contents(p))
    }
    pub(super) fn viewing_media(&self) -> bool {
        self.tab.content.media_path().is_some()
    }
    pub(super) fn active_index(&self) -> usize {
        self.background_tabs.active()
    }
    pub(super) fn tab_count(&self) -> usize {
        if self.folder().is_some() || self.tab.content.is_home() {
            self.background_tabs.count()
        } else {
            self.background_tabs.count() - 1
        }
    }
    pub(super) fn tab_at(&self, i: usize) -> Option<&TabState> {
        if i >= self.tab_count() {
            return None;
        }
        if i == self.background_tabs.active() {
            Some(&self.tab)
        } else {
            self.background_tabs.get(i)
        }
    }
    pub(super) fn tab_at_mut(&mut self, i: usize) -> Option<&mut TabState> {
        if i >= self.tab_count() {
            return None;
        }
        if i == self.background_tabs.active() {
            Some(&mut self.tab)
        } else {
            self.background_tabs.get_mut(i)
        }
    }
    pub(super) fn root_for(&self, path: &Path) -> Option<PathBuf> {
        self.shelf.root_for(self.root().map(PathBuf::as_path), path)
    }
    pub(super) fn origin_in(&self, path: &Path) -> Option<PathBuf> {
        self.shelf.root_origin(path).map(Path::to_path_buf)
    }
    pub(super) fn remember_recent(&mut self, path: PathBuf) {
        self.shelf.remember_recent(path);
    }
    pub(super) fn align_root(&mut self, requested: &Path, canonical: &Path) {
        self.shelf.align_root(requested, canonical);
    }
    pub(super) fn reveal_current(&mut self) -> bool {
        if self.tab.content.is_home() {
            return false;
        }
        let Some(root) = self.tab.root.as_deref() else {
            return false;
        };
        if !self.shelf.roots().iter().any(|r| r.as_path() == root) {
            return false;
        }
        let Some(folder) = self.tab.folder() else {
            return false;
        };
        self.nav.reveal(root, folder)
    }
    pub(super) fn can_navigate(&self, step: Step) -> bool {
        if self.picking {
            return false;
        }
        if step == Step::Up && self.tab.content.is_viewing() && self.folder().is_some() {
            return true;
        }
        if self.viewing_media() && matches!(step, Step::Back | Step::Forward) {
            let direction = if step == Step::Back {
                Direction::Previous
            } else {
                Direction::Next
            };
            return super::media::media_neighbor(self, direction).is_some();
        }
        if self.tab.content.is_home() {
            return step == Step::Back
                && matches!(self.tab.home_trail, super::tab::HomeTrail::Resume(_));
        }
        if step == Step::Back && self.tab.from_home {
            return true;
        }
        if self
            .tab
            .root
            .as_ref()
            .and_then(|r| self.tab.nav.target(r, step))
            .is_some()
        {
            return true;
        }
        step == Step::Forward && matches!(self.tab.home_trail, super::tab::HomeTrail::Ahead)
    }
}
