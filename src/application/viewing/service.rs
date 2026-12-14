use super::{ViewerState, tab::TabState};
use crate::{
    application::{
        browsing::FolderContents,
        loading::{ImageRequest, ImageResult, LoadingCoordinator},
        navigation::Destination,
        ports::{BackgroundEvent, BackgroundPort, SettingsStore},
        settings::AppSettings,
    },
    domain::navigation::{Step, contains},
    domain::viewing::{Direction, DisplayMode},
};
use std::{path::PathBuf, sync::Arc};

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum ViewerCommand {
    OpenRoot(PathBuf),
    ExternalFolder(PathBuf),
    Navigate(Step),
    ToggleFavorite(PathBuf),
    BackgroundFolder(PathBuf),
    BackgroundItem(usize),
    ToggleBranch(PathBuf),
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
    tab: TabState,
    background_tabs: background_tabs::BackgroundTabs,
    restoring: Option<restore::Restore>,
    active: usize,
    visit_id: u64,
    display_mode: DisplayMode,
    picking: bool,
    error: Option<String>,
    loading: LoadingCoordinator,
    backend: Box<dyn BackgroundPort>,
    store: Box<dyn SettingsStore>,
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
        self.favorites
            .iter()
            .filter(|p| self.root().is_some_and(|r| contains(r, p)))
    }
    pub fn is_expanded(&self, path: &std::path::Path) -> bool {
        self.tab.expanded.contains(path)
    }
    pub fn display_mode(&self) -> DisplayMode {
        self.display_mode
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
            tab: Default::default(),
            background_tabs: Default::default(),
            restoring: settings
                .tabs
                .take()
                .map(|tabs| restore::Restore::new(tabs, settings.active)),
            active: 0,
            visit_id: 0,
            display_mode: settings.display_mode,
            error,
            picking: false,
            loading: Default::default(),
            backend,
            store,
        };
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
        self.folder().and_then(|p| self.contents(p))
    }
    pub fn request(&self, path: PathBuf, edge: u32) -> ImageRequest {
        self.loading.request(path, edge)
    }
    /// `current` is the display unit or visible thumbnails; other missing images are prefetch.
    pub fn request_images(
        &mut self,
        wanted: &[ImageRequest],
        current: &[ImageRequest],
        missing: Vec<ImageRequest>,
    ) {
        self.loading.replace(wanted);
        let (display, prefetch) = missing.into_iter().partition(|r| current.contains(r));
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
                root: self.tab.root.clone(),
                folder: self.folder().cloned(),
                display_mode: self.display_mode,
            })
            .err();
    }
    pub fn remember_offset(&mut self, offset: f32) {
        self.tab.nav.offset = offset;
    }
    pub fn restore_position(&self) -> (f32, bool) {
        (self.tab.nav.offset, self.tab.nav.reveal)
    }
    pub fn can_navigate(&self, step: Step) -> bool {
        !self.picking
            && self
                .tab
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
        let count = contents.as_ref().map_or(0, |c| c.images.len());
        let items = contents.as_ref().map_or(0, |c| c.item_count());
        match command {
            ViewerCommand::ExternalFolder(path) if !self.picking && !self.state().viewing => {
                if let Some(root) = self.tab.root.clone() {
                    self.start(Destination::External(root, path), None)
                } else if matches!(self.tab.nav.pending, Some(Destination::Restore(..))) {
                    self.tab.nav.after_restore = Some(path);
                } else if self.tab.nav.pending.is_none() {
                    self.start(Destination::Root(path), None)
                }
            }
            ViewerCommand::OpenRoot(path) => self.start(Destination::Root(path), None),
            ViewerCommand::Navigate(step) if self.can_navigate(step) => {
                if let Some(path) = self
                    .tab
                    .root
                    .as_ref()
                    .and_then(|r| self.tab.nav.target(r, step))
                {
                    self.go_to(path.to_owned(), Some(step));
                }
            }
            ViewerCommand::OpenInExplorer(path) if !self.picking => {
                if self
                    .tab
                    .root
                    .as_ref()
                    .is_some_and(|root| contains(root, &path))
                {
                    self.backend.open_in_explorer(path);
                }
            }
            ViewerCommand::ToggleFavorite(path)
                if !self.picking && self.root().is_some_and(|r| contains(r, &path)) =>
            {
                if let Some(i) = self.favorites.iter().position(|p| p == &path) {
                    self.favorites.remove(i);
                } else {
                    self.favorites.push(path);
                }
                self.save();
            }
            ViewerCommand::ToggleBranch(path) => self.tab.toggle_branch(path),
            ViewerCommand::OpenFolder(path) => {
                let collapse = self.tab.is_expanded_ancestor(&path);
                self.go_to(path, None);
                self.tab.collapse_on_arrival = collapse;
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
            ViewerCommand::Next | ViewerCommand::Previous => {
                let direction = if command == ViewerCommand::Next {
                    Direction::Next
                } else {
                    Direction::Previous
                };
                let mode = self.display_mode;
                self.state_mut().navigate(mode, count, direction);
                self.tab.record_image();
            }
            ViewerCommand::MoveSelection(delta) => self.move_selection(delta, items),
            ViewerCommand::SetDisplayMode(mode) => {
                self.display_mode = mode;
                self.save();
            }
            _ => {}
        }
    }
    pub fn poll(&mut self) -> Vec<ImageResult> {
        let mut images = Vec::new();
        for event in self.backend.poll() {
            match event {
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
        images
    }
}
impl Drop for ViewerService {
    fn drop(&mut self) {
        if self.root().is_some() {
            self.save();
        }
    }
}
