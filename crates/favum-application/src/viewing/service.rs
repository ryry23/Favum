use crate::{
    effect::{Effect, MediaEffect},
    ids::VisitId,
    loading::ImageResult,
    navigation::Destination,
    ports::{BackgroundEvent, EffectRunner, SettingsStore},
    settings::{AppSettings, thumbnail_edge, volume},
};
use favum_domain::{
    navigation::Step,
    shelf::Shelf,
    viewing::{Direction, DisplayMode},
};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq)]
pub enum ViewerCommand {
    OpenRoot(PathBuf),
    OpenBookmark(PathBuf),
    OpenLibrary(PathBuf),
    OpenRecent(PathBuf),
    BackgroundBookmark(PathBuf),
    BackgroundLibrary(PathBuf),
    Navigate(Step),
    ToggleBookmark(PathBuf),
    AddBookmark(PathBuf),
    RemoveBookmark(PathBuf),
    MoveBookmark(usize, usize),
    MoveLibrary(usize, usize),
    RemoveLibrary(PathBuf),
    CollapseTree,
    CollapseAllBranches,
    RevealCurrentFolder,
    NewHomeTab,
    BackgroundFolder(PathBuf),
    BackgroundItem(usize),
    ToggleBranch(PathBuf),
    OpenFolder(PathBuf),
    OpenInExplorer(PathBuf),
    LaunchExecutable(PathBuf),
    PickFolder,
    SelectTab(usize),
    MoveTab(usize, usize),
    CloseTab(usize),
    RestoreTab,
    SelectItem(usize),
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
    pub fn new(runner: Box<dyn EffectRunner>, mut store: Box<dyn SettingsStore>) -> Self {
        let (mut settings, error) = match store.load() {
            Ok(s) => (s, None),
            Err(e) => (AppSettings::default(), Some(e)),
        };
        let restored = settings.root.take();
        let folder = settings.folder.take();
        let mut service = Self {
            model: super::model::Model {
                shelf: Shelf::new(settings.bookmarks, settings.roots, settings.recent),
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
            if let Some((root, tab_folder)) = service
                .model
                .restoring
                .as_ref()
                .and_then(super::restore::Restore::first_root_target)
            {
                service.start(Destination::Restore(root, Some(tab_folder)), None);
            } else {
                service.model.restoring = None;
            }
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
                BackgroundEvent::ExplorerOpened(Err(error))
                | BackgroundEvent::ExecutableLaunched(Err(error)) => {
                    self.model.error = Some(error);
                }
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
            .shelf
            .can_explore(self.root().map(PathBuf::as_path), path)
    }
    pub(super) fn root_for(&self, path: &Path) -> Option<PathBuf> {
        self.model
            .shelf
            .root_for(self.root().map(PathBuf::as_path), path)
    }
    pub(super) fn remember_recent(&mut self, path: PathBuf) {
        self.model.shelf.remember_recent(path);
    }
    pub(super) fn add_bookmark(&mut self, path: PathBuf) {
        if self.model.shelf.add_bookmark(path) {
            self.save();
        }
    }
    pub(super) fn remove_bookmark(&mut self, path: PathBuf) {
        if self.model.shelf.remove_bookmark(&path) {
            self.save();
        }
    }
    pub(super) fn move_bookmark(&mut self, from: usize, to: usize) {
        if self.model.shelf.move_bookmark(from, to) {
            self.save();
        }
    }
    pub(super) fn move_library(&mut self, from: usize, to: usize) {
        if self.model.shelf.move_root(from, to) {
            self.save();
        }
    }
    pub(super) fn remove_library(&mut self, path: PathBuf) {
        if !self.model.shelf.remove_root(&path) {
            return;
        }
        self.model.nav.forget_origin(&path);
        let mut tab = self.tab_count();
        while tab > 0 {
            tab -= 1;
            if self.tab_at(tab).and_then(|state| state.root.as_ref()) == Some(&path) {
                self.close_tab(tab);
            }
        }
        if self
            .root()
            .is_some_and(|root| !self.model.shelf.roots().iter().any(|r| r == root))
            && self.folder().is_none()
        {
            self.model.tab.root = None;
        }
        self.save();
    }
    pub(super) fn open_nav(&mut self, path: PathBuf) {
        self.model.tab.pending_from_home = Some(self.model.tab.content.is_home());
        self.start(Destination::Root(path), None);
    }
    pub(super) fn open_bookmark(&mut self, path: PathBuf) {
        self.model.tab.pending_from_home = Some(self.model.tab.content.is_home());
        if let Some(origin) = self.model.shelf.root_origin(&path).map(Path::to_path_buf) {
            if origin == path {
                self.start(Destination::Root(path), None);
            } else {
                self.start(Destination::Folder(origin, path), None);
            }
        } else {
            // Outside library roots: open as temporary root without adding to library roots.
            self.start(Destination::Root(path), None);
        }
    }
    pub(super) fn toggle_nav(&mut self, path: PathBuf) {
        let Some(origin) = self.origin_in(&path) else {
            return;
        };
        self.model.nav.toggle(&origin, &path);
        self.save();
    }
    pub(super) fn origin_in(&self, path: &Path) -> Option<PathBuf> {
        self.model.shelf.root_origin(path).map(Path::to_path_buf)
    }
    pub(super) fn reveal_current(&mut self) -> bool {
        let Some(folder) = self.folder().cloned() else {
            return false;
        };
        let Some(root) = self.model.tab.root.clone() else {
            return false;
        };
        if self.model.shelf.roots().iter().any(|r| r == &root) {
            return self.model.nav.reveal(&root, &folder);
        }
        false
    }
    pub(super) fn reset_to_home(&mut self) {
        self.suspend();
        self.model.tab.root = None;
        self.model.tab.nav = Default::default();
        self.model.tab.from_home = false;
        self.model.tab.pending_from_home = None;
        self.model.tab.home_trail = super::tab::HomeTrail::None;
        self.model.tab.content = super::tab_content::TabContent::Home;
        self.model.tab.browser.selection = None;
        self.activate();
    }
    pub(super) fn show_home(&mut self) {
        self.suspend();
        self.model.tab.nav.history.discard_forward();
        let resume = std::mem::replace(
            &mut self.model.tab.content,
            super::tab_content::TabContent::Home,
        );
        self.model.tab.home_trail = super::tab::HomeTrail::Resume(resume);
        self.activate();
    }
    pub(super) fn leave_home(&mut self) {
        let super::tab::HomeTrail::Resume(resume) =
            std::mem::replace(&mut self.model.tab.home_trail, super::tab::HomeTrail::Ahead)
        else {
            self.model.tab.home_trail = super::tab::HomeTrail::None;
            return;
        };
        self.suspend();
        self.model.tab.content = resume;
        self.activate();
        self.save();
    }
    pub(super) fn open_home(&mut self) {
        if self.model.picking {
            return;
        }
        if self.tab_count() == 0 {
            self.model.tab = super::tab::TabState {
                content: super::tab_content::TabContent::Home,
                ..Default::default()
            };
            self.activate();
            self.save();
            return;
        }
        if self.model.tab.content.is_home() {
            return;
        }
        self.show_home();
        self.save();
    }
    pub(super) fn align_root(&mut self, requested: &Path, canonical: &Path) {
        self.model.shelf.align_root(requested, canonical);
    }
    pub(super) fn open_registered(&mut self, path: PathBuf) {
        self.model.shelf.register_root(path.clone());
        if self.root() == Some(&path) {
            if self.folder() != Some(&path) || self.model.tab.content.is_viewing() {
                self.go_to(path, None);
            } else {
                self.remember_recent(path);
                self.save();
            }
        } else {
            self.model.tab.pending_from_home = Some(false);
            self.start(Destination::Root(path), None);
        }
    }
}

impl Drop for ViewerService {
    fn drop(&mut self) {
        // Panic-time persistence suppression is enforced by SettingsStore in Infrastructure.
        self.record_current_media_position();
        if self.root().is_some()
            || !self.model.shelf.roots().is_empty()
            || !self.model.shelf.bookmarks().is_empty()
            || !self.model.shelf.recent().is_empty()
            || !self.model.media_state.positions().is_empty()
        {
            self.save();
        }
    }
}
