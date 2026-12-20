use super::{ViewerState, tab::TabState};
use crate::{
    application::{
        browsing::FolderContents,
        ids::{PreviewId, VisitId},
        loading::{DecodedImage, ImageRequest, ImageResult, LoadingCoordinator},
        navigation::Destination,
        ports::{BackgroundEvent, BackgroundPort, MediaSnapshot, SettingsStore, TabPreviewRequest},
        settings::{AppSettings, NavExpand, NavGroup, thumbnail_edge, thumbnail_pitch, volume},
    },
    domain::{
        library::Library,
        navigation::{Step, contains},
        viewing::{Direction, DisplayMode},
    },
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
pub(crate) struct ViewerService {
    pub(super) library: Library,
    pub(super) nav: NavExpand,
    pub(super) nav_branches: HashMap<PathBuf, Vec<PathBuf>>,
    pub(super) nav_pending: HashSet<PathBuf>,
    pub(super) tab: TabState,
    pub(super) background_tabs: super::background_tabs::Tabs,
    pub(super) restoring: Option<super::restore::Restore>,
    pub(super) active: usize,
    pub(super) visit_id: VisitId,
    pub(super) display_mode: DisplayMode,
    pub(super) thumbnail_edge: u32,
    pub(super) picking: bool,
    pub(super) error: Option<String>,
    pub(super) loading: LoadingCoordinator,
    pub(super) posted: Option<(Vec<ImageRequest>, Vec<ImageRequest>)>,
    pub(super) media: MediaSnapshot,
    pub(super) volume: f32,
    pub(super) autoplay: bool,
    pub(super) volume_before_mute: Option<f32>,
    pub(super) preview_id: PreviewId,
    pub(super) preview_request: Option<TabPreviewRequest>,
    pub(super) preview_result: Option<DecodedImage>,
    pub(super) media_request: Option<(u64, PathBuf)>,
    pub(super) effects: crate::application::effect::Effects,
    pub(super) backend: Box<dyn BackgroundPort>,
    pub(super) store: Box<dyn SettingsStore>,
}
/// `true` when the list tab should move to `path`. An image tab never matches.
fn list_nav(tab: &TabState, path: &Path) -> Option<bool> {
    if tab.content.is_viewing() {
        return None;
    }
    let folder = tab.folder()?;
    if folder == path {
        return Some(false);
    }
    let root = tab.root.as_deref()?;
    ((contains(folder, path) || contains(path, folder)) && contains(root, path)).then_some(true)
}
static EMPTY_VIEWER: ViewerState = ViewerState {
    selected: None,
    viewing: false,
    units: None,
    metadata_pending: false,
    metadata: Vec::new(),
};
static MEDIA_VIEWER: ViewerState = ViewerState {
    selected: Some(0),
    viewing: true,
    units: None,
    metadata_pending: false,
    metadata: Vec::new(),
};
impl ViewerService {
    pub fn state(&self) -> &ViewerState {
        match &self.tab.content {
            super::tab_content::TabContent::Image(v)
            | super::tab_content::TabContent::Document { viewer: v, .. } => v,
            super::tab_content::TabContent::Media { .. } => &MEDIA_VIEWER,
            super::tab_content::TabContent::List | super::tab_content::TabContent::Favorites => {
                &EMPTY_VIEWER
            }
        }
    }
    pub(super) fn state_mut(&mut self) -> &mut ViewerState {
        self.tab
            .content
            .viewer_mut()
            .expect("viewer state mut requires Image or Document tab content")
    }
    pub fn folder(&self) -> Option<&PathBuf> {
        self.tab.folder()
    }
    pub fn root(&self) -> Option<&PathBuf> {
        self.tab.root.as_ref()
    }
    pub fn favorites(&self) -> impl Iterator<Item = &PathBuf> {
        self.library.favorites().iter()
    }
    pub fn opened(&self) -> impl Iterator<Item = &PathBuf> {
        self.library.opened().iter()
    }
    pub fn recent(&self) -> impl Iterator<Item = &PathBuf> {
        self.library.recent().iter()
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
        self.tab.content.is_favorites()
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
            library: Library::new(settings.favorites, settings.opened, settings.recent),
            nav: settings.nav,
            nav_branches: HashMap::new(),
            nav_pending: HashSet::new(),
            tab: Default::default(),
            background_tabs: Default::default(),
            restoring: settings
                .tabs
                .take()
                .map(|tabs| super::restore::Restore::new(tabs, settings.active)),
            active: 0,
            visit_id: VisitId::default(),
            display_mode: settings.display_mode,
            thumbnail_edge: thumbnail_edge(settings.thumbnail_edge),
            error: error.map(|e| e.to_string()),
            picking: false,
            loading: Default::default(),
            posted: None,
            media: MediaSnapshot::default(),
            volume: volume(settings.volume),
            autoplay: false,
            volume_before_mute: None,
            preview_id: PreviewId::default(),
            preview_request: None,
            preview_result: None,
            media_request: None,
            effects: Default::default(),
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
        self.loading.generation().get()
    }
    pub fn contents(&self, folder: &PathBuf) -> Option<Arc<FolderContents>> {
        self.tab.browser.contents.get(folder).cloned()
    }
    pub fn current_contents(&self) -> Option<Arc<FolderContents>> {
        if self.tab.content.is_favorites() {
            return Some(Arc::new(FolderContents {
                folders: self.library.favorites().to_vec(),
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
        match &self.tab.content {
            super::tab_content::TabContent::Media { .. } => 0,
            super::tab_content::TabContent::Document { frames, .. } => *frames,
            _ => self.current_contents().map(|c| c.images.len()).unwrap_or(0),
        }
    }
    pub fn document_path(&self) -> Option<&PathBuf> {
        self.tab.content.document_path()
    }
    fn media_neighbor(&self, direction: Direction) -> Option<&PathBuf> {
        let media = &self.tab.current()?.media;
        let path = self.tab.content.media_path()?;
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
        self.effects
            .push(crate::application::effect::Effect::Media(
                crate::application::effect::MediaEffect::SetVolume(next),
            ));
        self.media.volume = next;
        self.flush_effects();
        self.save();
    }
    pub fn media_path(&self) -> Option<&PathBuf> {
        self.tab.content.media_path()
    }
    pub fn media(&self) -> &MediaSnapshot {
        &self.media
    }
    pub fn viewing_media(&self) -> bool {
        self.tab.content.media_path().is_some()
    }
    pub fn viewing_path(&self) -> Option<&PathBuf> {
        self.tab
            .content
            .is_viewing()
            .then(|| self.tab.image())
            .flatten()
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
            .library
            .favorites()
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
            self.effects
                .push(crate::application::effect::Effect::ScanCover {
                    epoch: self.tab.browser.epoch,
                    scope: origin,
                    path: folder,
                });
            self.flush_effects();
        }
    }
    fn refresh_folder(&mut self) {
        let Some(folder) = self.folder().cloned() else {
            return;
        };
        if self.tab.browser.pending.insert(folder.clone()) {
            self.backend
                .scan_folder(self.tab.browser.epoch.get(), folder);
        }
    }
    /// `current` is the display unit or visible thumbnails; other missing images are prefetch.
    pub(super) fn flush_effects(&mut self) {
        let effects = std::mem::take(&mut self.effects).into_vec();
        let active_scope = self.tab.root.clone().unwrap_or_default();
        for effect in effects {
            match effect {
                crate::application::effect::Effect::Visit { id, destination } => {
                    self.backend.visit(id.get(), destination);
                }
                crate::application::effect::Effect::Activate { generation, scope } => {
                    self.backend.set_generation(generation);
                    self.backend.replace_images(Vec::new(), Vec::new());
                    self.backend.stop_media();
                    self.backend.set_scope(scope);
                }
                crate::application::effect::Effect::ScanFolder { epoch, scope, path } => {
                    self.backend.set_scope(scope);
                    self.backend.scan_folder(epoch.get(), path);
                }
                crate::application::effect::Effect::ScanCover { epoch, scope, path } => {
                    self.backend.set_scope(scope);
                    self.backend.scan_cover(epoch.get(), path);
                    self.backend.set_scope(active_scope.clone());
                }
                crate::application::effect::Effect::ScanTree { epoch, scope, path } => {
                    self.backend.set_scope(scope);
                    self.backend.scan_tree(epoch.get(), path);
                    self.backend.set_scope(active_scope.clone());
                }
                crate::application::effect::Effect::ReadMetadata { generation, images } => {
                    self.backend.read_metadata(generation, images);
                }
                crate::application::effect::Effect::ReadFrames {
                    generation,
                    scope,
                    path,
                } => {
                    self.backend.set_scope(scope);
                    self.backend.read_frames(generation, path);
                }
                crate::application::effect::Effect::ReplaceImages { display, prefetch } => {
                    self.backend.replace_images(display, prefetch);
                }
                crate::application::effect::Effect::TabPreview(request) => {
                    self.backend.request_tab_preview(request);
                }
                crate::application::effect::Effect::Media(media) => match media {
                    crate::application::effect::MediaEffect::Open { generation, path } => {
                        self.backend.open_media(generation, path);
                    }
                    crate::application::effect::MediaEffect::Play => self.backend.play_media(),
                    crate::application::effect::MediaEffect::Pause => self.backend.pause_media(),
                    crate::application::effect::MediaEffect::Seek(s) => self.backend.seek_media(s),
                    crate::application::effect::MediaEffect::Stop => self.backend.stop_media(),
                    crate::application::effect::MediaEffect::SetVolume(v) => {
                        self.backend.set_media_volume(v);
                    }
                },
                crate::application::effect::Effect::OpenInExplorer { scope, path } => {
                    self.backend.set_scope(scope);
                    self.backend.open_in_explorer(path);
                }
                crate::application::effect::Effect::PickFolder => self.backend.pick_folder(),
                crate::application::effect::Effect::Save(settings) => {
                    let _ = self.store.save(&settings);
                }
            }
        }
    }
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
        self.effects
            .push(crate::application::effect::Effect::ReplaceImages { display, prefetch });
        self.flush_effects();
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
                favorites: self.library.favorites().to_vec(),
                opened: self.library.opened().to_vec(),
                recent: self.library.recent().to_vec(),
                root: self.tab.root.clone(),
                folder: self.folder().cloned(),
                display_mode: self.display_mode,
                thumbnail_edge: self.thumbnail_edge,
                nav: self.nav.clone(),
                volume: self.volume,
            })
            .err()
            .map(|e| e.to_string());
    }
    pub fn remember_offset(&mut self, offset: f32) {
        self.tab.nav.offset = offset;
    }
    pub fn restore_position(&self) -> (f32, bool) {
        (self.tab.nav.offset, self.tab.nav.reveal)
    }
    fn can_explore(&self, path: &Path) -> bool {
        self.library
            .can_explore(self.root().map(PathBuf::as_path), path)
    }
    pub(super) fn root_for(&self, path: &Path) -> Option<PathBuf> {
        let mut best = self.root().filter(|root| contains(root, path));
        for opened in self.library.opened() {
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
        self.library.remember_recent(path);
    }
    fn add_favorite(&mut self, path: PathBuf) {
        if self.library.add_favorite(path) {
            self.nav
                .retain_known(self.library.favorites(), self.library.opened());
            self.save();
        }
    }
    fn remove_favorite(&mut self, path: PathBuf) {
        if !self.library.remove_favorite(&path) {
            return;
        }
        self.nav.forget_origin(NavGroup::Favorites, &path);
        self.save();
    }
    fn remove_opened(&mut self, path: PathBuf) {
        if !self.library.remove_opened(&path) {
            return;
        }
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
            .is_some_and(|root| !self.library.opened().iter().any(|opened| opened == root))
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
    pub(super) fn open_nav(&mut self, path: PathBuf) {
        if let Some((index, enter)) = self.nearest_list_tab(&path) {
            if index != self.active {
                self.select_tab_with(index, false);
            }
            if enter {
                self.go_to(path, None);
            }
            return;
        }
        if !self.tab.content.is_viewing()
            && (self.folder().is_some() || self.tab.content.is_favorites())
        {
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
    pub(super) fn origin_in(&self, group: NavGroup, path: &Path) -> Option<PathBuf> {
        match group {
            NavGroup::Favorites => self.library.favorite_origin(path),
            NavGroup::Opened => self.library.opened_origin(path),
        }
        .map(Path::to_path_buf)
    }
    pub(super) fn reveal_current(&mut self) {
        let Some(folder) = self.folder().cloned() else {
            return;
        };
        let Some(root) = self.tab.root.clone() else {
            return;
        };
        if self
            .library
            .favorites()
            .iter()
            .any(|favorite| favorite == &root)
        {
            self.nav.reveal(NavGroup::Favorites, &root, &folder);
        } else if self.library.opened().iter().any(|opened| opened == &root) {
            self.nav.reveal(NavGroup::Opened, &root, &folder);
        }
    }
    fn open_favorites_index(&mut self) {
        if self.picking {
            return;
        }
        if self.tab.content.is_viewing() {
            let tab = TabState {
                content: super::tab_content::TabContent::Favorites,
                ..Default::default()
            };
            self.insert_beside(tab, true);
            return;
        }
        if self.tab_count() == 0 {
            self.tab = TabState {
                content: super::tab_content::TabContent::Favorites,
                ..Default::default()
            };
            self.activate();
            self.save();
            return;
        }
        if self.tab.content.is_favorites() {
            return;
        }
        self.suspend();
        self.tab.content = super::tab_content::TabContent::Favorites;
        self.tab.browser.selection = None;
        self.activate();
        self.save();
    }
    pub(super) fn align_opened(&mut self, requested: &Path, canonical: &Path) {
        self.library.align_opened(requested, canonical);
    }
    fn open_registered(&mut self, path: PathBuf) {
        self.library.register_opened(path.clone());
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
        matches!(self.tab.content, super::tab_content::TabContent::Image(_))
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
        if self.picking && !super::modal::Modal::PickingFolder.allows(&command) {
            return;
        }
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
                self.effects
            .push(crate::application::effect::Effect::OpenInExplorer {
                scope: self.tab.root.clone().unwrap_or_default(),
                path,
            });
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
                    && (self
                        .library
                        .favorites()
                        .iter()
                        .any(|favorite| favorite == &path)
                        || self.root().is_some_and(|root| contains(root, &path))
                        || self
                            .library
                            .opened()
                            .iter()
                            .any(|opened| contains(opened, &path))) =>
            {
                if self
                    .library
                    .favorites()
                    .iter()
                    .any(|favorite| favorite == &path)
                {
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
                self.effects
                    .push(crate::application::effect::Effect::PickFolder);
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
                if let Some(viewer) = self.tab.content.viewer_mut() {
                    viewer.navigate(mode, count, direction);
                }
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
                    self.effects
                        .push(crate::application::effect::Effect::Media(
                            crate::application::effect::MediaEffect::Pause,
                        ));
                    self.media.playing = false;
                } else {
                    self.effects
                        .push(crate::application::effect::Effect::Media(
                            crate::application::effect::MediaEffect::Play,
                        ));
                    self.media.playing = true;
                }
            }
            ViewerCommand::SeekMedia(ratio) if self.viewing_media() => {
                let seconds = ratio.clamp(0., 1.) * self.media.duration.max(0.);
                self.effects
                    .push(crate::application::effect::Effect::Media(
                        crate::application::effect::MediaEffect::Seek(seconds),
                    ));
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
        self.flush_effects();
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
                BackgroundEvent::ExplorerOpened(Err(error)) => self.error = Some(error.to_string()),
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
        self.flush_effects();
        images
    }
    fn sync_media(&mut self) {
        if !self.viewing_media() {
            return;
        }
        let snapshot = self.backend.media_snapshot();
        if snapshot.generation != self.loading.generation()
            || self.tab.content.media_path() != Some(&snapshot.path)
        {
            return;
        }
        if let Some(error) = snapshot.error.clone() {
            self.error = Some(error.to_string());
            self.autoplay = false;
        }
        self.media = snapshot;
        if self.media.ready && self.autoplay {
            self.autoplay = false;
            self.effects
                .push(crate::application::effect::Effect::Media(
                    crate::application::effect::MediaEffect::Play,
                ));
            self.media.playing = true;
        }
        self.media.volume = self.volume;
    }
}
impl Drop for ViewerService {
    fn drop(&mut self) {
        if self.root().is_some()
            || self.tab.content.is_favorites()
            || !self.library.opened().is_empty()
        {
            self.save();
        }
    }
}
