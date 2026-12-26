use crate::{
    browsing::{FolderContents, ListItemMeta},
    ports::MediaSnapshot,
    viewing::{TabKind, ViewerService, ViewerState},
};
use favum_domain::{
    navigation::Step,
    viewing::{Direction, DisplayMode, ListViewStyle},
};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

pub struct ViewModel<'a> {
    service: &'a ViewerService,
}

impl<'a> ViewModel<'a> {
    pub fn new(service: &'a ViewerService) -> Self {
        Self { service }
    }

    pub fn state(&self) -> &'a ViewerState {
        self.service.state()
    }

    pub fn generation(&self) -> u64 {
        self.service.generation()
    }

    pub fn active_index(&self) -> usize {
        self.service.active_index()
    }

    pub fn tab_count(&self) -> usize {
        self.service.tab_count()
    }

    pub fn tab_kind(&self, index: usize) -> TabKind {
        self.service.tab_kind(index)
    }

    pub fn tab_folder(&self, index: usize) -> Option<&'a PathBuf> {
        self.service.tab_folder(index)
    }

    pub fn tab_name(&self, index: usize) -> Option<String> {
        self.service.tab_name(index)
    }

    pub fn tab_label(&self, index: usize) -> String {
        self.service.tab_label(index)
    }

    pub fn tab_tip_path(&self, index: usize) -> Option<&'a PathBuf> {
        self.service.tab_tip_path(index)
    }

    pub fn tab_progress(&self, index: usize) -> Option<(usize, usize)> {
        self.service.tab_progress(index)
    }

    pub fn tab_pending(&self, index: usize) -> bool {
        self.service.tab_pending(index)
    }

    pub fn last_opened_tab(&self) -> Option<usize> {
        self.service.last_opened_tab()
    }

    pub fn folder(&self) -> Option<&'a PathBuf> {
        self.service.folder()
    }

    pub fn root(&self) -> Option<&'a PathBuf> {
        self.service.root()
    }

    pub fn bookmarks(&self) -> impl Iterator<Item = &'a PathBuf> {
        self.service.bookmarks()
    }

    pub fn roots(&self) -> impl Iterator<Item = &'a PathBuf> {
        self.service.roots()
    }

    pub fn is_bookmarked(&self, path: &Path) -> bool {
        self.service.is_bookmarked(path)
    }

    pub fn recent(&self) -> impl Iterator<Item = &'a PathBuf> {
        self.service.recent()
    }

    pub fn tree_open(&self) -> Option<&'a PathBuf> {
        self.service.tree_open()
    }

    pub fn is_expanded(&self, origin: &Path, path: &Path) -> bool {
        self.service.is_expanded(origin, path)
    }

    pub fn is_home(&self) -> bool {
        self.service.is_home()
    }

    pub fn tree_pending(&self, path: &Path) -> bool {
        self.service.tree_pending(path)
    }

    pub fn tree_known(&self, path: &Path) -> bool {
        self.service.tree_known(path)
    }

    pub fn tree_folders(&self, folder: &Path) -> &[PathBuf] {
        self.service.tree_folders(folder)
    }

    pub fn cover_image(&self, folder: &Path) -> Option<&Path> {
        self.service.cover_image(folder)
    }

    pub fn current_contents(&self) -> Option<Arc<FolderContents>> {
        self.service.current_contents()
    }

    pub fn view_count(&self) -> usize {
        self.service.view_count()
    }

    pub fn list_selection(&self) -> Option<usize> {
        self.service.list_selection()
    }

    pub fn restore_position(&self) -> (f32, bool) {
        self.service.restore_position()
    }

    pub fn can_navigate(&self, step: Step) -> bool {
        self.service.can_navigate(step)
    }

    pub fn can_step_media(&self, direction: Direction) -> bool {
        self.service.can_step_media(direction)
    }

    pub fn document_path(&self) -> Option<&'a PathBuf> {
        self.service.document_path()
    }

    pub fn media_path(&self) -> Option<&'a PathBuf> {
        self.service.media_path()
    }

    pub fn viewing_path(&self) -> Option<&'a PathBuf> {
        self.service.viewing_path()
    }

    pub fn media(&self) -> &'a MediaSnapshot {
        self.service.media()
    }

    pub fn viewing_media(&self) -> bool {
        self.service.viewing_media()
    }

    pub fn display_mode(&self) -> DisplayMode {
        self.service.display_mode()
    }

    pub fn list_view_style(&self) -> ListViewStyle {
        self.service.list_view_style()
    }

    pub fn item_meta(&self, path: &Path) -> Option<&'a ListItemMeta> {
        self.service.item_meta(path)
    }

    pub fn spread_cover(&self) -> bool {
        self.service.spread_cover()
    }

    pub fn sidebar_visible(&self) -> bool {
        self.service.sidebar_visible()
    }

    pub fn thumbnail_edge(&self) -> u32 {
        self.service.thumbnail_edge()
    }

    pub fn list_row_edge(&self) -> u32 {
        self.service.list_row_edge()
    }

    pub fn error(&self) -> Option<String> {
        self.service.error()
    }

    pub fn error_ref(&self) -> Option<&crate::error::ViewerError> {
        self.service.error_ref()
    }

    pub fn is_picking(&self) -> bool {
        self.service.is_picking()
    }
}
