use super::{ViewerService, ViewerState, tab_content::TabContent};
use crate::{browsing::FolderContents, loading::ImageRequest, ports::MediaSnapshot};
use favum_domain::{navigation::Step, viewing::DisplayMode};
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

impl ViewerService {
    pub fn state(&self) -> &ViewerState {
        match &self.model.tab.content {
            TabContent::Image(v) | TabContent::Document { viewer: v, .. } => v,
            TabContent::Media { .. } => &MEDIA_VIEWER,
            TabContent::Folder | TabContent::Home => &EMPTY_VIEWER,
        }
    }
    pub(super) fn state_mut(&mut self) -> &mut ViewerState {
        self.model
            .tab
            .content
            .viewer_mut()
            .expect("viewer state mut requires Image or Document tab content")
    }
    pub fn folder(&self) -> Option<&PathBuf> {
        if self.model.tab.content.is_home() {
            None
        } else {
            self.model.tab.folder()
        }
    }
    pub fn root(&self) -> Option<&PathBuf> {
        if self.model.tab.content.is_home() {
            None
        } else {
            self.model.tab.root.as_ref()
        }
    }
    pub fn bookmarks(&self) -> impl Iterator<Item = &PathBuf> {
        self.model.shelf.bookmarks().iter()
    }
    pub fn roots(&self) -> impl Iterator<Item = &PathBuf> {
        self.model.shelf.roots().iter()
    }
    pub fn is_bookmarked(&self, path: &Path) -> bool {
        self.model.shelf.bookmarks().iter().any(|p| p == path)
    }
    pub fn recent(&self) -> impl Iterator<Item = &PathBuf> {
        self.model.shelf.recent().iter()
    }
    pub fn tree_open(&self) -> Option<&PathBuf> {
        self.model.nav.expanded_root()
    }
    pub fn is_expanded(&self, origin: &Path, path: &Path) -> bool {
        self.model.nav.is_expanded(origin, path)
    }
    pub fn is_home(&self) -> bool {
        self.model.tab.content.is_home()
    }
    pub fn tree_pending(&self, path: &Path) -> bool {
        self.model.tree.is_pending(path)
    }
    pub fn tree_known(&self, path: &Path) -> bool {
        self.contents(path).is_some() || self.model.tree.contains(path)
    }
    pub fn display_mode(&self) -> DisplayMode {
        self.model.display_mode
    }
    pub fn spread_cover(&self) -> bool {
        self.model.spread_cover
    }
    pub fn thumbnail_edge(&self) -> u32 {
        self.model.thumbnail_edge
    }
    pub fn is_picking(&self) -> bool {
        self.model.picking
    }
    pub fn error(&self) -> Option<String> {
        self.model.error.as_ref().map(ToString::to_string)
    }
    pub fn generation(&self) -> u64 {
        self.model.loading.generation().get()
    }
    pub fn contents(&self, folder: &Path) -> Option<Arc<FolderContents>> {
        self.model.tab.browser.contents.get(folder).cloned()
    }
    pub fn current_contents(&self) -> Option<Arc<FolderContents>> {
        self.folder().and_then(|p| self.contents(p))
    }
    pub fn request(&self, path: PathBuf, width: u32, height: u32) -> ImageRequest {
        self.model.loading.request(path, width, height)
    }
    pub fn request_scoped(
        &self,
        path: PathBuf,
        scope_hint: PathBuf,
        width: u32,
        height: u32,
    ) -> ImageRequest {
        let mut request = self.model.loading.request(path, width, height);
        request.scope = self
            .model
            .shelf
            .root_for(self.root().map(PathBuf::as_path), &scope_hint);
        request
    }
    pub fn request_frame(
        &self,
        path: PathBuf,
        frame: u32,
        width: u32,
        height: u32,
    ) -> ImageRequest {
        let mut request = self.model.loading.request(path, width, height);
        request.frame = Some(frame);
        request
    }
    pub fn view_count(&self) -> usize {
        match &self.model.tab.content {
            TabContent::Media { .. } => 0,
            TabContent::Document { frames, .. } => *frames,
            _ => self.current_contents().map(|c| c.images.len()).unwrap_or(0),
        }
    }
    pub fn document_path(&self) -> Option<&PathBuf> {
        self.model.tab.content.document_path()
    }
    pub fn media_path(&self) -> Option<&PathBuf> {
        self.model.tab.content.media_path()
    }
    pub fn media(&self) -> &MediaSnapshot {
        self.model.media_state.snapshot()
    }
    pub fn viewing_media(&self) -> bool {
        self.model.tab.content.media_path().is_some()
    }
    pub fn viewing_path(&self) -> Option<&PathBuf> {
        self.model
            .tab
            .content
            .is_viewing()
            .then(|| self.model.tab.image())
            .flatten()
    }
    pub fn cover_image(&self, folder: &Path) -> Option<PathBuf> {
        if let Some(contents) = self.contents(folder)
            && let Some(image) = contents.images.first()
        {
            return Some(image.path.clone());
        }
        self.model.tab.browser.covers.get(folder).cloned().flatten()
    }
    pub fn tree_folders(&self, folder: &Path) -> Vec<PathBuf> {
        if let Some(contents) = self.contents(folder) {
            return contents.folders.clone();
        }
        if let Some(folders) = self.model.tree.branches.get(folder) {
            return folders.clone();
        }
        self.model
            .tab
            .browser
            .branches
            .get(folder)
            .cloned()
            .unwrap_or_default()
    }
    pub fn restore_position(&self) -> (f32, bool) {
        (self.model.tab.nav.offset, self.model.tab.nav.reveal)
    }
    pub fn can_navigate(&self, step: Step) -> bool {
        if self.model.picking {
            return false;
        }
        if step == Step::Up && self.model.tab.content.is_viewing() && self.folder().is_some() {
            return true;
        }
        if self.viewing_media() && matches!(step, Step::Back | Step::Forward) {
            let direction = if step == Step::Back {
                favum_domain::viewing::Direction::Previous
            } else {
                favum_domain::viewing::Direction::Next
            };
            return self.can_step_media(direction);
        }
        if self.model.tab.content.is_home() {
            return step == Step::Back
                && matches!(self.model.tab.home_trail, super::tab::HomeTrail::Resume(_));
        }
        if step == Step::Back && self.model.tab.from_home {
            return true;
        }
        if self
            .model
            .tab
            .root
            .as_ref()
            .and_then(|r| self.model.tab.nav.target(r, step))
            .is_some()
        {
            return true;
        }
        step == Step::Forward && matches!(self.model.tab.home_trail, super::tab::HomeTrail::Ahead)
    }
    pub fn active_index(&self) -> usize {
        self.model.background_tabs.active()
    }
    pub fn list_selection(&self) -> Option<usize> {
        self.model.tab.browser.selection
    }
}
