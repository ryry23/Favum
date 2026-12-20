use crate::{
    effect::{Effect, MediaEffect},
    ids::VisitId,
    loading::ImageResult,
    navigation::Destination,
    ports::{BackgroundEvent, EffectRunner, MediaSnapshot, SettingsStore},
    settings::{AppSettings, NavGroup, thumbnail_edge, volume},
};
use pixhive_domain::{
    library::Library,
    navigation::Step,
    viewing::{Direction, DisplayMode},
};
use std::path::PathBuf;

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
    SetThumbnailEdge(u32),
    RefreshFolder,
    Seek(usize),
    TogglePlayback,
    StepMedia(Direction),
    ToggleMute,
    SeekMedia(f64),
    SetVolume(f32),
}

pub struct ViewerService {
    pub(super) model: super::model::Model,
    pub(super) runner: Box<dyn EffectRunner>,
    pub(super) store: Box<dyn SettingsStore>,
}

impl std::ops::Deref for ViewerService {
    type Target = super::model::Model;
    fn deref(&self) -> &Self::Target {
        &self.model
    }
}

impl std::ops::DerefMut for ViewerService {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.model
    }
}

impl ViewerService {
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
                active: 0,
                mru: Vec::new(),
                visit_id: VisitId::default(),
                display_mode: settings.display_mode,
                thumbnail_edge: thumbnail_edge(settings.thumbnail_edge),
                error: error.map(|e| e.to_string()),
                picking: false,
                loading: Default::default(),
                posted: None,
                media: MediaSnapshot::default(),
                volume: volume(settings.volume),
                media_state: super::media::MediaState::new(volume(settings.volume)),
                preview: super::preview::PreviewState::default(),
                effects: Default::default(),
            },
            runner,
            store,
        };
        let initial_volume = service.volume;
        service
            .effects
            .push(Effect::Media(MediaEffect::SetVolume(initial_volume)));
        service.flush_effects();
        if let Some(root) = restored {
            service.start(Destination::Restore(root, folder), None);
        } else {
            service.tab.content = super::tab_content::TabContent::Home;
        }
        service
    }

    #[allow(dead_code)]
    pub fn view_model(&self) -> crate::view_model::ViewModel<'_> {
        crate::view_model::ViewModel::new(self)
    }

    pub(super) fn flush_effects(&mut self) {
        let effects = std::mem::take(&mut self.effects).into_vec();
        if !effects.is_empty() {
            self.runner.run(effects);
        }
    }

    pub fn execute(&mut self, command: ViewerCommand) {
        if self.picking && !super::modal::Modal::PickingFolder.allows(&command) {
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
                    self.preview.accept(id, result);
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
                BackgroundEvent::Media(snapshot) => self.apply_media_snapshot(snapshot),
                BackgroundEvent::SaveFailed(error) => self.error = Some(error.to_string()),
                other => self.adopt(other),
            }
        }
        self.settle();
        self.flush_effects();
        images
    }
}

impl Drop for ViewerService {
    fn drop(&mut self) {
        if self.root().is_some()
            || self.tab.content.is_root_list()
            || !self.library.opened().is_empty()
        {
            self.save();
        }
    }
}
