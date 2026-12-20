use super::{ViewerState, tab::TabState};
use crate::{
    application::{
        browsing::FolderContents,
        loading::{DecodedImage, ImageRequest, ImageResult, LoadingCoordinator},
        navigation::Destination,
        ports::{BackgroundEvent, BackgroundPort, MediaSnapshot, SettingsStore, TabPreviewRequest},
        settings::{AppSettings, NavExpand, NavGroup, thumbnail_edge, thumbnail_pitch, volume},
    },
    domain::navigation::{Step, contains},
    domain::viewing::{Direction, DisplayMode},
};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::Arc,
};

#[derive(Debug, PartialEq)]
pub(crate) enum ViewerCommand {
    OpenRoot(PathBuf),
    OpenFavorite(PathBuf),
    OpenOpened(PathBuf),
    OpenRecent(PathBuf),
    BackgroundFavorite(PathBuf),
    BackgroundOpened(PathBuf),
    Navigate(Step),
    ToggleFavorite(PathBuf),
    AddFavorite(PathBuf),
    RemoveFavorite(PathBuf),
    RemoveOpened(PathBuf),
    CollapseTree,
    ToggleGroup(NavGroup),
    OpenFavoritesIndex,
    BackgroundFolder(PathBuf),
    BackgroundItem(usize),
    ToggleBranch { group: NavGroup, path: PathBuf },
    OpenFolder(PathBuf),
    OpenInExplorer(PathBuf),
    PickFolder,
    SelectTab(usize),
    MoveTab(usize, usize),
    CloseTab(usize),
    OpenItem(usize),
    ShowList,
    Next,
    Previous,
    MoveSelection(isize),
    SetDisplayMode(DisplayMode),
    SetThumbnailEdge(u32),
    RefreshFolder,
    Seek(usize),
    TogglePlayback,
    StepMedia(Direction),
    ToggleMute,
    SeekMedia(f64),
    SetVolume(f32),
}
#[path = "background_tabs.rs"]
mod background_tabs;
#[path = "restore.rs"]
mod restore;
#[path = "tabs.rs"]
mod tabs;
#[path = "visit.rs"]
mod visit;
pub(crate) struct ViewerService {
    favorites: Vec<PathBuf>,
    opened: Vec<PathBuf>,
    recent: Vec<PathBuf>,
    nav: NavExpand,
    nav_branches: HashMap<PathBuf, Vec<PathBuf>>,
    nav_pending: HashSet<PathBuf>,
    tab: TabState,
    background_tabs: background_tabs::BackgroundTabs,
    restoring: Option<restore::Restore>,
    active: usize,
    visit_id: u64,
    display_mode: DisplayMode,
    thumbnail_edge: u32,
    picking: bool,
    error: Option<String>,
    loading: LoadingCoordinator,
    posted: Option<(Vec<ImageRequest>, Vec<ImageRequest>)>,
    media: MediaSnapshot,
    volume: f32,
    autoplay: bool,
    volume_before_mute: Option<f32>,
    preview_id: u64,
    preview_request: Option<TabPreviewRequest>,
    preview_result: Option<DecodedImage>,
    media_request: Option<(u64, PathBuf)>,
    backend: Box<dyn BackgroundPort>,
    store: Box<dyn SettingsStore>,
}
/// `true` when the list tab should move to `path`. An image tab never matches.
fn list_nav(tab: &TabState, path: &Path) -> Option<bool> {
    if tab.viewer.viewing {
        return None;
    }
    let folder = tab.folder()?;
    if folder == path {
        return Some(false);
    }
    let root = tab.root.as_deref()?;
    ((contains(folder, path) || contains(path, folder)) && contains(root, path)).then_some(true)
}
impl ViewerService {
    pub fn state(&self) -> &ViewerState {
        &self.tab.viewer
    }
    fn state_mut(&mut self) -> &mut ViewerState {
        &mut self.tab.viewer
    }
    pub fn folder(&self) -> Option<&PathBuf> {
        self.tab.folder()
    }
    pub fn root(&self) -> Option<&PathBuf> {
        self.tab.root.as_ref()
    }
    pub fn favorites(&self) -> impl Iterator<Item = &PathBuf> {
        self.favorites.iter()
    }
    pub fn opened(&self) -> impl Iterator<Item = &PathBuf> {
        self.opened.iter()
    }
    pub fn recent(&self) -> impl Iterator<Item = &PathBuf> {
        self.recent.iter()
    }
    pub fn tree_open(&self) -> Option<&PathBuf> {
        self.nav.expanded_root(NavGroup::Opened)
    }
    pub fn group_open(&self, group: NavGroup) -> bool {
        self.nav.group_open(group)
    }
    pub fn is_expanded(&self, group: NavGroup, origin: &Path, path: &Path) -> bool {
        self.nav.is_expanded(group, origin, path)
    }
    pub fn favorites_list(&self) -> bool {
        self.tab.favorites_list
    }
    pub fn tree_pending(&self, path: &Path) -> bool {
        self.nav_pending.contains(path)
    }
    pub fn tree_known(&self, path: &Path) -> bool {
        self.contents(&path.to_path_buf()).is_some() || self.nav_branches.contains_key(path)
    }
    pub fn display_mode(&self) -> DisplayMode {
        self.display_mode
    }
    pub fn thumbnail_edge(&self) -> u32 {
        self.thumbnail_edge
    }
    pub fn is_picking(&self) -> bool {
        self.picking
    }
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }
    pub fn new(backend: Box<dyn BackgroundPort>, mut store: Box<dyn SettingsStore>) -> Self {
        let (mut settings, error) = match store.load() {
            Ok(s) => (s, None),
            Err(e) => (AppSettings::default(), Some(e)),
        };
        let restored = settings.root.take();
        let folder = settings.folder.take();
        let mut service = Self {
            favorites: settings.favorites,
            opened: settings.opened,
            recent: settings.recent,
            nav: settings.nav,
            nav_branches: HashMap::new(),
            nav_pending: HashSet::new(),
            tab: Default::default(),
            background_tabs: Default::default(),
            restoring: settings
                .tabs
                .take()
                .map(|tabs| restore::Restore::new(tabs, settings.active)),
            active: 0,
            visit_id: 0,
            display_mode: settings.display_mode,
            thumbnail_edge: thumbnail_edge(settings.thumbnail_edge),
            error,
            picking: false,
            loading: Default::default(),
            posted: None,
            media: MediaSnapshot::default(),
            volume: volume(settings.volume),
            autoplay: false,
            volume_before_mute: None,
            preview_id: 0,
            preview_request: None,
            preview_result: None,
            media_request: None,
            backend,
            store,
        };
        service.backend.set_media_volume(service.volume);
        if let Some(root) = restored {
            service.start(Destination::Restore(root, folder), None);
        }
        service
    }
    pub fn generation(&self) -> u64 {
        self.loading.generation()
    }
    pub fn contents(&self, folder: &PathBuf) -> Option<Arc<FolderContents>> {
        self.tab.browser.contents.get(folder).cloned()
    }
    pub fn current_contents(&self) -> Option<Arc<FolderContents>> {
        if self.tab.favorites_list {
            return Some(Arc::new(FolderContents {
                folders: self.favorites.clone(),
                ..Default::default()
            }));
        }
        self.folder().and_then(|p| self.contents(p))
    }
    pub fn request(&self, path: PathBuf, width: u32, height: u32) -> ImageRequest {
        self.loading.request(path, width, height)
    }
    pub fn request_frame(
        &self,
        path: PathBuf,
        frame: u32,
        width: u32,
        height: u32,
    ) -> ImageRequest {
        let mut request = self.loading.request(path, width, height);
        request.frame = Some(frame);
        request
    }
    pub fn view_count(&self) -> usize {
        if self.tab.media.is_some() {
            0
        } else if self.tab.document.is_some() {
            self.tab.frames
        } else {
            self.current_contents().map(|c| c.images.len()).unwrap_or(0)
        }
    }
    pub fn document_path(&self) -> Option<&PathBuf> {
        self.tab.document.as_ref()
    }
    fn media_neighbor(&self, direction: Direction) -> Option<&PathBuf> {
        let media = &self.tab.current()?.media;
        let path = self.tab.media.as_ref()?;
        let index = media.iter().position(|p| p == path)?;
        media.get(match direction {
            Direction::Previous => index.checked_sub(1)?,
            Direction::Next => index + 1,
        })
    }
    pub fn can_step_media(&self, direction: Direction) -> bool {
        self.viewing_media() && self.media_neighbor(direction).is_some()
    }
    fn change_volume(&mut self, next: f32) {
        let next = volume(next);
        if next == self.volume {
            return;
        }
        if next == 0. {
            self.volume_before_mute = Some(self.volume);
        }
        self.volume = next;
        self.backend.set_media_volume(next);
        self.media.volume = next;
        self.save();
    }
    pub fn media_path(&self) -> Option<&PathBuf> {
        self.tab.media.as_ref()
    }
    pub fn media(&self) -> &MediaSnapshot {
        &self.media
    }
    pub fn viewing_media(&self) -> bool {
        self.state().viewing && self.tab.media.is_some()
    }
    pub fn viewing_path(&self) -> Option<&PathBuf> {
        self.state().viewing.then(|| self.tab.image()).flatten()
    }
    pub fn cover_image(&self, folder: &PathBuf) -> Option<PathBuf> {
        if let Some(contents) = self.contents(folder) {
            return contents.images.first().map(|image| image.path.clone());
        }
        self.tab.browser.covers.get(folder).cloned().flatten()
    }
    pub fn tree_folders(&self, folder: &PathBuf) -> Vec<PathBuf> {
        if let Some(contents) = self.contents(folder) {
            return contents.folders.clone();
        }
        if let Some(folders) = self.nav_branches.get(folder) {
            return folders.clone();
        }
        self.tab
            .browser
            .branches
            .get(folder)
            .cloned()
            .unwrap_or_default()
    }
    pub fn request_cover(&mut self, folder: PathBuf) {
        if self.contents(&folder).is_some()
            || self.tab.browser.covers.contains_key(&folder)
            || !self.tab.browser.pending.is_empty()
            || !self.nav_pending.is_empty()
        {
            return;
        }
        let origin = self
            .favorites
            .iter()
            .find(|favorite| *favorite == &folder)
            .cloned()
            .or_else(|| {
                self.tab
                    .root
                    .as_ref()
                    .filter(|root| contains(root, &folder))
                    .cloned()
            });
        let Some(origin) = origin else {
            return;
        };
        if self.tab.browser.pending.insert(folder.clone()) {
            self.backend.set_scope(origin);
            self.backend.scan_cover(self.tab.browser.epoch, folder);
            self.backend
                .set_scope(self.tab.root.clone().unwrap_or_default());
        }
    }
    fn refresh_folder(&mut self) {
        let Some(folder) = self.folder().cloned() else {
            return;
        };
        if self.tab.browser.pending.insert(folder.clone()) {
            self.backend.scan_folder(self.tab.browser.epoch, folder);
        }
    }
    /// `current` is the display unit or visible thumbnails; other missing images are prefetch.
    pub fn request_images(
        &mut self,
        wanted: &[ImageRequest],
        current: &[ImageRequest],
        missing: Vec<ImageRequest>,
    ) {
        let (display, prefetch): (Vec<_>, Vec<_>) =
            missing.into_iter().partition(|r| current.contains(r));
        self.loading.replace(wanted);
        if self
            .posted
            .as_ref()
            .is_some_and(|(sent_display, sent_prefetch)| {
                sent_display == &display && sent_prefetch == &prefetch
            })
        {
            return;
        }
        self.posted = Some((display.clone(), prefetch.clone()));
        self.backend.replace_images(display, prefetch);
    }
    pub fn save(&mut self) {
        if self.restoring.is_some() {
            return;
        }
        self.error = self
            .store
            .save(&AppSettings {
                tabs: Some(self.snapshot()),
                active: self.active,
                favorites: self.favorites.clone(),
                opened: self.opened.clone(),
                recent: self.recent.clone(),
                root: self.tab.root.clone(),
                folder: self.folder().cloned(),
                display_mode: self.display_mode,
                thumbnail_edge: self.thumbnail_edge,
                nav: self.nav.clone(),
                volume: self.volume,
            })
            .err();
    }
    pub fn remember_offset(&mut self, offset: f32) {
        self.tab.nav.offset = offset;
    }
    pub fn restore_position(&self) -> (f32, bool) {
        (self.tab.nav.offset, self.tab.nav.reveal)
    }
    fn can_explore(&self, path: &Path) -> bool {
        self.opened.iter().any(|opened| contains(opened, path))
            || self
                .favorites
                .iter()
                .any(|favorite| contains(favorite, path))
            || self.root().is_some_and(|root| contains(root, path))
    }
    fn root_for(&self, path: &Path) -> Option<PathBuf> {
        let mut best = self.root().filter(|root| contains(root, path));
        for opened in &self.opened {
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
        self.recent.retain(|item| item != &path);
        self.recent.insert(0, path);
        self.recent.truncate(10);
    }
    fn add_favorite(&mut self, path: PathBuf) {
        if !self.favorites.iter().any(|favorite| favorite == &path) {
            self.favorites.push(path);
            self.nav.retain_known(&self.favorites, &self.opened);
            self.save();
        }
    }
    fn remove_favorite(&mut self, path: PathBuf) {
        let Some(index) = self.favorites.iter().position(|favorite| favorite == &path) else {
            return;
        };
        self.favorites.remove(index);
        self.nav.forget_origin(NavGroup::Favorites, &path);
        self.save();
    }
    fn remove_opened(&mut self, path: PathBuf) {
        let Some(index) = self.opened.iter().position(|opened| opened == &path) else {
            return;
        };
        self.opened.remove(index);
        self.nav.forget_origin(NavGroup::Opened, &path);
        let mut tab = self.tab_count();
        while tab > 0 {
            tab -= 1;
            if self.tab_at(tab).and_then(|state| state.root.as_ref()) == Some(&path) {
                self.close_tab(tab);
            }
        }
        if self
            .root()
            .is_some_and(|root| !self.opened.iter().any(|opened| opened == root))
            && self.folder().is_none()
        {
            self.tab.root = None;
        }
        self.save();
    }
    fn nearest_list_tab(&self, path: &Path) -> Option<(usize, bool)> {
        let mut best: Option<(usize, usize, bool)> = None;
        for index in 0..self.tab_count() {
            let Some(enter) = self.tab_at(index).and_then(|tab| list_nav(tab, path)) else {
                continue;
            };
            let distance = index.abs_diff(self.active);
            if best.is_none_or(|(best_distance, _, _)| distance < best_distance) {
                best = Some((distance, index, enter));
            }
        }
        best.map(|(_, index, enter)| (index, enter))
    }
    fn open_nav(&mut self, path: PathBuf) {
        if let Some((index, enter)) = self.nearest_list_tab(&path) {
            if index != self.active {
                self.select_tab_with(index, false);
            }
            if enter {
                self.go_to(path, None);
            }
            return;
        }
        if !self.state().viewing && (self.folder().is_some() || self.tab.favorites_list) {
            self.start(Destination::Root(path), None);
        } else {
            self.queue_own_root(path, true);
        }
    }
    fn toggle_nav(&mut self, group: NavGroup, path: PathBuf) {
        let Some(origin) = self.origin_in(group, &path) else {
            return;
        };
        self.nav.toggle(group, &origin, &path);
        self.save();
    }
    fn origin_in(&self, group: NavGroup, path: &Path) -> Option<PathBuf> {
        let roots = match group {
            NavGroup::Favorites => &self.favorites,
            NavGroup::Opened => &self.opened,
        };
        roots
            .iter()
            .filter(|root| contains(root, path))
            .max_by_key(|root| root.components().count())
            .cloned()
    }
    pub(super) fn reveal_current(&mut self) {
        let Some(folder) = self.folder().cloned() else {
            return;
        };
        let Some(root) = self.tab.root.clone() else {
            return;
        };
        if self.favorites.iter().any(|favorite| favorite == &root) {
            self.nav.reveal(NavGroup::Favorites, &root, &folder);
        } else if self.opened.iter().any(|opened| opened == &root) {
            self.nav.reveal(NavGroup::Opened, &root, &folder);
        }
    }
    fn open_favorites_index(&mut self) {
        if self.picking {
            return;
        }
        if self.state().viewing {
            let tab = TabState {
                favorites_list: true,
                ..Default::default()
            };
            self.insert_beside(tab, true);
            return;
        }
        if self.tab_count() == 0 {
            self.tab = TabState {
                favorites_list: true,
                ..Default::default()
            };
            self.activate();
            self.save();
            return;
        }
        if self.tab.favorites_list {
            return;
        }
        self.suspend();
        self.tab.favorites_list = true;
        self.tab.viewer = Default::default();
        self.tab.clear_open();
        self.tab.browser.selection = None;
        self.activate();
        self.save();
    }
    fn align_opened(&mut self, requested: &Path, canonical: &Path) {
        if requested == canonical {
            return;
        }
        let Some(index) = self.opened.iter().position(|path| path == requested) else {
            return;
        };
        if self.opened.iter().any(|path| path == canonical) {
            self.opened.remove(index);
        } else {
            self.opened[index] = canonical.to_path_buf();
        }
    }
    fn open_registered(&mut self, path: PathBuf) {
        if !self.opened.iter().any(|opened| opened == &path) {
            self.opened.push(path.clone());
        }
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
    fn showing_image(&self) -> bool {
        self.state().viewing && self.tab.document.is_none() && self.tab.media.is_none()
    }
    pub fn can_navigate(&self, step: Step) -> bool {
        if self.picking {
            return false;
        }
        if step == Step::Up && self.showing_image() && self.folder().is_some() {
            return true;
        }
        self.tab
            .root
            .as_ref()
            .and_then(|r| self.tab.nav.target(r, step))
            .is_some()
    }
    pub fn active_index(&self) -> usize {
        self.active
    }
    pub fn list_selection(&self) -> Option<usize> {
        self.tab.browser.selection
    }
    fn move_selection(&mut self, delta: isize, count: usize) {
        if count > 0 {
            self.tab.browser.selection = Some(
                self.tab
                    .browser
                    .selection
                    .unwrap_or(0)
                    .saturating_add_signed(delta)
                    .min(count - 1),
            );
        }
    }
    pub fn execute(&mut self, command: ViewerCommand) {
        let contents = self.current_contents();
        let count = self.view_count();
        let items = contents.as_ref().map_or(0, |c| c.item_count());
        match command {
            ViewerCommand::OpenRoot(path) => self.open_registered(path),
            ViewerCommand::OpenRecent(path) if !self.picking => {
                self.queue_own_root(path, true);
            }
            ViewerCommand::OpenFavorite(path) | ViewerCommand::OpenOpened(path)
                if !self.picking =>
            {
                self.open_nav(path)
            }
            ViewerCommand::BackgroundFavorite(path) | ViewerCommand::BackgroundOpened(path)
                if !self.picking =>
            {
                self.queue_own_root(path, false)
            }
            ViewerCommand::Navigate(step) if self.can_navigate(step) => {
                if step == Step::Up && self.showing_image() {
                    self.show_image_folder();
                } else if let Some(path) = self
                    .tab
                    .root
                    .as_ref()
                    .and_then(|r| self.tab.nav.target(r, step))
                {
                    self.go_to(path.to_owned(), Some(step));
                }
            }
            ViewerCommand::OpenInExplorer(path) if !self.picking && self.can_explore(&path) => {
                self.backend.open_in_explorer(path);
            }
            ViewerCommand::AddFavorite(path)
                if !self.picking && self.root().is_some_and(|root| contains(root, &path)) =>
            {
                self.add_favorite(path);
            }
            ViewerCommand::RemoveFavorite(path) if !self.picking => self.remove_favorite(path),
            ViewerCommand::RemoveOpened(path) if !self.picking => self.remove_opened(path),
            ViewerCommand::CollapseTree => {
                self.nav.collapse_root(NavGroup::Opened);
                self.save();
            }
            ViewerCommand::ToggleGroup(group) if !self.picking => {
                self.nav.toggle_group(group);
                self.save();
            }
            ViewerCommand::OpenFavoritesIndex => self.open_favorites_index(),
            ViewerCommand::ToggleFavorite(path)
                if !self.picking
                    && (self.favorites.iter().any(|favorite| favorite == &path)
                        || self.root().is_some_and(|root| contains(root, &path))
                        || self.opened.iter().any(|opened| contains(opened, &path))) =>
            {
                if self.favorites.iter().any(|favorite| favorite == &path) {
                    self.remove_favorite(path);
                } else {
                    self.add_favorite(path);
                }
            }
            ViewerCommand::ToggleBranch { group, path } if !self.picking => {
                self.toggle_nav(group, path);
            }
            ViewerCommand::OpenFolder(path) if !self.picking => {
                if !self.state().viewing && self.root().is_some_and(|root| contains(root, &path)) {
                    self.go_to(path, None);
                } else {
                    self.open_nav(path);
                }
            }
            ViewerCommand::MoveTab(from, to) if !self.picking => self.move_tab(from, to),
            ViewerCommand::SelectTab(i) if !self.picking => self.select_tab(i),
            ViewerCommand::CloseTab(i) if !self.picking => self.close_tab(i),
            ViewerCommand::PickFolder if !self.picking => {
                self.picking = true;
                self.backend.pick_folder();
            }
            ViewerCommand::PickFolder => {}
            ViewerCommand::BackgroundFolder(path) if !self.picking => self.queue_folder(path),
            ViewerCommand::BackgroundItem(i) if !self.picking && !self.state().viewing => {
                self.open_item(i, true)
            }
            ViewerCommand::OpenItem(i) if !self.picking && !self.state().viewing => {
                self.open_item(i, false)
            }

            ViewerCommand::ShowList if self.state().viewing => self.local_step(Step::Back),
            ViewerCommand::Next if !self.state().viewing => self.move_selection(1, items),
            ViewerCommand::Previous if !self.state().viewing => self.move_selection(-1, items),
            ViewerCommand::Next | ViewerCommand::Previous if !self.viewing_media() => {
                let direction = if command == ViewerCommand::Next {
                    Direction::Next
                } else {
                    Direction::Previous
                };
                let mode = self.display_mode;
                self.state_mut().navigate(mode, count, direction);
                self.tab.record_image();
            }
            ViewerCommand::Seek(index) if self.state().viewing && !self.viewing_media() => {
                let mode = self.display_mode;
                if self.state_mut().seek(mode, count, index) {
                    self.tab.record_image();
                }
            }
            ViewerCommand::StepMedia(direction) if self.viewing_media() && !self.picking => {
                if let Some(path) = self.media_neighbor(direction).cloned() {
                    let playing = self.media.playing || self.autoplay;
                    self.suspend();
                    self.tab.browser.selection = self.tab.current().and_then(|c| c.index_of(&path));
                    self.tab.show_media(path, false);
                    self.activate();
                    self.error = None;
                    self.autoplay = playing;
                    self.save();
                }
            }
            ViewerCommand::ToggleMute if self.viewing_media() => {
                self.change_volume(if self.volume > 0. {
                    0.
                } else {
                    self.volume_before_mute.unwrap_or(0.5)
                });
            }
            ViewerCommand::TogglePlayback if self.viewing_media() => {
                if !self.media.ready {
                    self.autoplay = !self.autoplay;
                    return;
                }
                if self.media.playing {
                    self.backend.pause_media();
                    self.media.playing = false;
                } else {
                    self.backend.play_media();
                    self.media.playing = true;
                }
            }
            ViewerCommand::SeekMedia(ratio) if self.viewing_media() => {
                let seconds = ratio.clamp(0., 1.) * self.media.duration.max(0.);
                self.backend.seek_media(seconds);
                self.media.position = seconds;
            }
            ViewerCommand::SetVolume(next) if self.viewing_media() => {
                self.change_volume(next);
            }
            ViewerCommand::MoveSelection(delta) => self.move_selection(delta, items),
            ViewerCommand::RefreshFolder if !self.picking => self.refresh_folder(),
            ViewerCommand::SetDisplayMode(mode) if !self.viewing_media() => {
                self.display_mode = mode;
                self.save();
            }
            ViewerCommand::SetThumbnailEdge(edge) if !self.picking => {
                let edge = thumbnail_edge(edge);
                if edge != self.thumbnail_edge {
                    let factor = thumbnail_pitch(edge) / thumbnail_pitch(self.thumbnail_edge);
                    self.thumbnail_edge = edge;
                    self.tab.nav.scale_offsets(factor);
                    for tab in &mut self.background_tabs.tabs {
                        tab.nav.scale_offsets(factor);
                    }
                    if let Some(restoring) = &mut self.restoring {
                        restoring.scale_offsets(factor);
                    }
                    self.save();
                }
            }
            _ => {}
        }
    }
    pub fn poll(&mut self) -> Vec<ImageResult> {
        let mut images = Vec::new();
        for event in self.backend.poll() {
            match event {
                BackgroundEvent::TabPreview { id, result } => {
                    if self.preview_request.as_ref().is_some_and(|r| r.id == id) {
                        self.preview_result = result.ok();
                    }
                }
                BackgroundEvent::Image(result) if self.loading.accepts(&result.request) => {
                    images.push(result)
                }
                BackgroundEvent::ExplorerOpened(Err(error)) => self.error = Some(error),
                BackgroundEvent::Picked(path) => {
                    self.picking = false;
                    if let Some(path) = path {
                        self.execute(ViewerCommand::OpenRoot(path));
                    }
                }
                other => self.adopt(other),
            }
        }
        self.settle();
        self.sync_media();
        images
    }
    fn sync_media(&mut self) {
        if !self.viewing_media() {
            return;
        }
        let snapshot = self.backend.media_snapshot();
        if snapshot.generation != self.loading.generation()
            || self.tab.media.as_ref() != Some(&snapshot.path)
        {
            return;
        }
        if let Some(error) = snapshot.error.clone() {
            self.error = Some(error);
            self.autoplay = false;
        }
        self.media = snapshot;
        if self.media.ready && self.autoplay {
            self.autoplay = false;
            self.backend.play_media();
            self.media.playing = true;
        }
        self.media.volume = self.volume;
    }
}
impl Drop for ViewerService {
    fn drop(&mut self) {
        if self.root().is_some() || self.tab.favorites_list || !self.opened.is_empty() {
            self.save();
        }
    }
}
