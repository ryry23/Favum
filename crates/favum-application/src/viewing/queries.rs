use super::{TabKind, ViewerService, ViewerState, media, tab::TabState};
use crate::{
    browsing::{FolderContents, ListItemMeta},
    loading::ImageRequest,
    ports::MediaSnapshot,
};
use favum_domain::{
    navigation::Step,
    viewing::{Direction, DisplayMode, ListViewStyle},
};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

impl ViewerService {
    pub fn state(&self) -> &ViewerState {
        self.model.state()
    }
    pub fn folder(&self) -> Option<&PathBuf> {
        self.model.folder()
    }
    pub fn root(&self) -> Option<&PathBuf> {
        self.model.root()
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
        self.model.tab.browser.contents.contains_key(path) || self.model.tree.contains(path)
    }
    pub fn display_mode(&self) -> DisplayMode {
        self.model.display_mode
    }
    pub fn list_view_style(&self) -> ListViewStyle {
        self.model.list_view_style
    }
    pub fn item_meta(&self, path: &Path) -> Option<&ListItemMeta> {
        self.model.tab.browser.item_meta.get(path)
    }
    pub fn spread_cover(&self) -> bool {
        self.model.spread_cover
    }
    pub fn sidebar_visible(&self) -> bool {
        self.model.sidebar_visible
    }
    pub fn thumbnail_edge(&self) -> u32 {
        self.model.thumbnail_edge
    }
    pub fn list_row_edge(&self) -> u32 {
        self.model.list_row_edge
    }
    pub fn is_picking(&self) -> bool {
        self.model.picking
    }
    pub fn error(&self) -> Option<String> {
        self.model.error.as_ref().map(ToString::to_string)
    }
    pub fn error_ref(&self) -> Option<&crate::error::ViewerError> {
        self.model.error.as_ref()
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
            super::tab_content::TabContent::Media { .. } => 0,
            super::tab_content::TabContent::Document { frames, .. } => *frames,
            _ => self
                .folder()
                .and_then(|p| self.model.tab.browser.contents.get(p))
                .map_or(0, |c| c.images.len()),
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
    pub fn cover_image(&self, folder: &Path) -> Option<&Path> {
        if let Some(contents) = self.model.tab.browser.contents.get(folder)
            && let Some(image) = contents.images.first()
        {
            return Some(image.path.as_path());
        }
        self.model
            .tab
            .browser
            .covers
            .get(folder)
            .and_then(Option::as_deref)
    }
    pub fn tree_folders(&self, folder: &Path) -> &[PathBuf] {
        if let Some(contents) = self.model.tab.browser.contents.get(folder) {
            return &contents.folders;
        }
        self.model
            .tree
            .branches
            .get(folder)
            .map_or(&[], Vec::as_slice)
    }
    pub fn restore_position(&self) -> (f32, bool) {
        (self.model.tab.nav.offset, self.model.tab.nav.reveal)
    }
    pub fn can_navigate(&self, step: Step) -> bool {
        self.model.can_navigate(step)
    }
    pub fn can_step_media(&self, direction: Direction) -> bool {
        self.model.viewing_media() && media::media_neighbor(&self.model, direction).is_some()
    }
    pub fn active_index(&self) -> usize {
        self.model.active_index()
    }
    pub fn tab_count(&self) -> usize {
        self.model.tab_count()
    }
    pub fn tab_kind(&self, i: usize) -> TabKind {
        self.model.tab_at(i).map_or(TabKind::Folder, TabState::kind)
    }
    pub fn tab_tip_path(&self, i: usize) -> Option<&PathBuf> {
        self.model.tab_at(i)?.tip_path()
    }
    pub fn tab_name(&self, i: usize) -> Option<String> {
        self.model.tab_at(i).and_then(TabState::display_name)
    }
    pub fn tab_label(&self, i: usize) -> String {
        self.model
            .tab_at(i)
            .map_or_else(|| "list".into(), TabState::label)
    }
    pub fn tab_pending(&self, i: usize) -> bool {
        self.model.tab_at(i).is_some_and(TabState::is_placeholder)
    }
    pub fn last_opened_tab(&self) -> Option<usize> {
        self.model.background_tabs.last_opened()
    }
    #[cfg(test)]
    pub(super) fn tab_preview_target(&self, i: usize) -> Option<crate::ports::TabPreviewTarget> {
        self.model.tab_at(i)?.preview_target()
    }
    pub fn tab_folder(&self, i: usize) -> Option<&PathBuf> {
        self.model.tab_at(i)?.folder()
    }
    pub fn tab_progress(&self, i: usize) -> Option<(usize, usize)> {
        self.model.tab_at(i)?.progress()
    }
    pub fn list_selection(&self) -> Option<usize> {
        self.model.tab.browser.selection
    }
}
