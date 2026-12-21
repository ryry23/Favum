use crate::{
    effect::{Effect, MediaEffect},
    ids::VisitId,
    loading::ImageResult,
    navigation::Destination,
    ports::{BackgroundEvent, EffectRunner, SettingsStore},
    settings::{AppSettings, NavGroup, thumbnail_edge, volume},
};
use pixhive_domain::{
    library::Library,
    navigation::{Step, contains},
    viewing::{Direction, DisplayMode},
};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq)]
pub enum ViewerCommand {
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
    CollapseTree(NavGroup),
    CollapseAllBranches,
    RevealCurrentFolder,
    ToggleGroup(NavGroup),
    OpenFavoritesIndex,
    OpenOpenedIndex,
    BackgroundFolder(PathBuf),
    BackgroundItem(usize),
    ToggleBranch { group: NavGroup, path: PathBuf },
    OpenFolder(PathBuf),
    OpenInExplorer(PathBuf),
    PickFolder,
    SelectTab(usize),
    MoveTab(usize, usize),
    CloseTab(usize),
    NewHomeTab,
    OpenItem(usize),
    ShowList,
    Next,
    Previous,
    MoveSelection(isize),
    SetDisplayMode(DisplayMode),
    SetSpreadCover(bool),
    SetThumbnailEdge(u32),
    RefreshFolder,
    Seek(usize),
    TogglePlayback,
    StepMedia(Direction),
    ToggleMute,
    SeekMedia(f64),
    SeekMediaBy(f64),
    SetVolume(f32),
    StepVolume(f32),
}

pub struct ViewerService {
    pub(super) model: super::model::Model,
    pub(super) runner: Box<dyn EffectRunner>,
    pub(super) store: Box<dyn SettingsStore>,
}

impl ViewerService {
    pub fn set_display_resize(&mut self, opts: crate::loading::DisplayResize) {
        self.runner.set_display_resize(opts);
    }
    pub fn new(runner: Box<dyn EffectRunner>, mut store: Box<dyn SettingsStore>) -> Self {
        let (mut settings, error) = match store.load() {
            Ok(s) => (s, None),
            Err(e) => (AppSettings::default(), Some(e)),
        };
        let restored = settings.root.take();
        let folder = settings.folder.take();
        let mut service = Self {
            model: super::model::Model {
                library: Library::new(settings.favorites, settings.opened, settings.recent),
                nav: settings.nav,
                tree: super::tree::TreeCache::default(),
                tab: Default::default(),
                background_tabs: Default::default(),
                restoring: settings
                    .tabs
                    .take()
                    .map(|tabs| super::restore::Restore::new(tabs, settings.active)),
                visit_id: VisitId::default(),
                display_mode: settings.display_mode,
                spread_cover: settings.spread_cover,
                thumbnail_edge: thumbnail_edge(settings.thumbnail_edge),
                error,
                picking: false,
                loading: Default::default(),
                posted: None,
                media_state: super::media::MediaState::new(
                    volume(settings.volume),
                    settings.media_positions,
                ),
                preview: super::preview::PreviewState::default(),
                effects: Default::default(),
            },
            runner,
            store,
        };
        let initial_volume = service.model.media_state.volume();
        service
            .model
            .effects
            .push(Effect::Media(MediaEffect::SetVolume(initial_volume)));
        service.flush_effects();
        if let Some(root) = restored {
            service.start(Destination::Restore(root, folder), None);
        } else {
            service.model.tab.content = super::tab_content::TabContent::Home;
        }
        service
    }

    pub fn view_model(&self) -> crate::view_model::ViewModel<'_> {
        crate::view_model::ViewModel::new(self)
    }

    pub(super) fn flush_effects(&mut self) {
        let effects = std::mem::take(&mut self.model.effects).into_vec();
        if !effects.is_empty() {
            self.runner.run(effects);
        }
    }

    pub fn allows(&self, command: &ViewerCommand) -> bool {
        if self.model.picking {
            super::modal::Modal::PickingFolder.allows(command)
        } else {
            true
        }
    }

    pub fn execute(&mut self, command: ViewerCommand) {
        if !self.allows(&command) {
            return;
        }
        self.execute_command(command);
        self.flush_effects();
    }

    pub fn poll(&mut self) -> Vec<ImageResult> {
        let mut images = Vec::new();
        for event in self.runner.poll() {
            match event {
                BackgroundEvent::TabPreview { id, result } => {
                    self.model.preview.accept(id, result);
                }
                BackgroundEvent::Image(result) if self.model.loading.accepts(&result.request) => {
                    images.push(result)
                }
                BackgroundEvent::ExplorerOpened(Err(error)) => self.model.error = Some(error),
                BackgroundEvent::Picked(path) => {
                    self.model.picking = false;
                    if let Some(path) = path {
                        self.execute(ViewerCommand::OpenRoot(path));
                    }
                }
                BackgroundEvent::Media(snapshot) => self.apply_media_snapshot(snapshot),
                BackgroundEvent::SaveFailed(error) => self.model.error = Some(error),
                other => self.adopt(other),
            }
        }
        self.settle();
        self.flush_effects();
        images
    }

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
            self.model.tab = super::tab::TabState {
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
            self.model.tab = super::tab::TabState {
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

impl Drop for ViewerService {
    fn drop(&mut self) {
        if self.root().is_some()
            || self.model.tab.content.is_root_list()
            || !self.model.library.opened().is_empty()
        {
            self.save();
        }
    }
}
