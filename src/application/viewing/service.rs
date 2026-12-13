use super::ViewerState;
use crate::{
    application::navigation::{Destination, Navigation, Visit},
    domain::navigation::{Step, contains},
};
use crate::{
    application::{
        browsing::{BrowserState, FolderContents},
        loading::{ImageRequest, ImageResult, LoadingCoordinator},
        ports::{BackgroundEvent, BackgroundPort, SettingsStore},
        settings::AppSettings,
    },
    domain::viewing::{Direction, DisplayMode, display_units},
};
use std::{path::PathBuf, sync::Arc};

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum ViewerCommand {
    OpenRoot(PathBuf),
    ExternalFolder(PathBuf),
    Navigate(Step),
    OpenFolder(PathBuf),
    PickFolder,
    SelectItem(usize),
    OpenItem(usize),
    ShowList,
    Next,
    Previous,
    MoveSelection(isize),
    SetDisplayMode(DisplayMode),
}
pub(crate) struct ViewerService {
    state: ViewerState,
    settings: AppSettings,
    picking: bool,
    error: Option<String>,
    browser: BrowserState,
    loading: LoadingCoordinator,
    backend: Box<dyn BackgroundPort>,
    store: Box<dyn SettingsStore>,
    nav: Navigation,
}
impl ViewerService {
    pub fn state(&self) -> &ViewerState {
        &self.state
    }
    pub fn settings(&self) -> &AppSettings {
        &self.settings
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
        let state = ViewerState {
            display_mode: settings.display_mode,
            ..Default::default()
        };
        let restored = settings.root.take();
        let folder = settings.folder.take();
        let mut service = Self {
            state,
            settings,
            error,
            picking: false,
            browser: Default::default(),
            loading: Default::default(),
            backend,
            store,
            nav: Default::default(),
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
        self.browser.contents.get(folder).cloned()
    }
    pub fn current_contents(&self) -> Option<Arc<FolderContents>> {
        self.settings.folder.as_ref().and_then(|p| self.contents(p))
    }
    pub fn ensure_folder(&mut self, folder: PathBuf) {
        if !self
            .settings
            .root
            .as_ref()
            .is_some_and(|r| contains(r, &folder))
        {
            return;
        }
        if !self.browser.contents.contains_key(&folder)
            && self.browser.pending.insert(folder.clone())
        {
            self.backend.scan_folder(self.browser.epoch, folder);
        }
    }
    pub fn request(&self, path: PathBuf, edge: u32) -> ImageRequest {
        self.loading.request(path, edge)
    }
    pub fn request_images(&mut self, wanted: &[ImageRequest], missing: Vec<ImageRequest>) {
        self.loading.replace(wanted);
        self.backend.replace_images(missing);
    }
    pub fn save(&mut self) {
        self.error = self.store.save(&self.settings).err();
    }
    pub fn remember_offset(&mut self, offset: f32) {
        self.nav.offset = offset;
    }
    pub fn restore_position(&self) -> (f32, bool) {
        (self.nav.offset, self.nav.reveal)
    }
    pub fn can_navigate(&self, step: Step) -> bool {
        !self.picking
            && !self.state.viewing
            && self
                .settings
                .root
                .as_ref()
                .and_then(|r| self.nav.target(r, step))
                .is_some()
    }
    fn start(&mut self, destination: Destination, step: Option<Step>) {
        self.nav.id += 1;
        self.nav.pending = Some(destination.clone());
        self.nav.step = step;
        self.backend.visit(self.nav.id, destination);
    }
    fn go_to(&mut self, path: PathBuf, step: Option<Step>) {
        let Some(root) = self.settings.root.clone() else {
            return;
        };
        if self.picking
            || self.state.viewing
            || !contains(&root, &path)
            || (step.is_none() && self.settings.folder.as_ref() == Some(&path))
        {
            return;
        }
        self.start(Destination::Folder(root, path), step);
    }
    fn finish_visit(&mut self, result: Result<Visit, String>) {
        let Some(destination) = self.nav.pending.take() else {
            return;
        };
        let visit = match result {
            Ok(v) => v,
            Err(e) => {
                self.error = Some(e);
                match self.nav.step.take() {
                    Some(step @ (Step::Back | Step::Forward)) => {
                        self.nav.history.skip(step);
                        self.execute(ViewerCommand::Navigate(step));
                    }
                    Some(Step::Up) => self.nav.up_failed = true,
                    None => {}
                }
                return;
            }
        };
        let Visit {
            root,
            folder,
            contents,
        } = visit;
        if !contains(&root, &folder) {
            return;
        }
        if let Destination::Folder(expected, _) | Destination::External(expected, _) = &destination
        {
            if expected != &root
                || matches!(&destination,Destination::Folder(_,path) if path!=&folder)
                || (self.nav.step.is_none() && self.settings.folder.as_ref() == Some(&folder))
            {
                return;
            }
            let selected = self.browser.selection.and_then(|i| {
                let c = self.current_contents()?;
                c.folders
                    .get(i)
                    .cloned()
                    .or_else(|| c.image_index(i).map(|index| c.images[index].path.clone()))
            });
            self.nav.history.remember(selected, self.nav.offset);
            self.browser.epoch += 1;
            self.browser.pending.clear();
        } else {
            self.browser.reset();
            self.nav.history = Default::default();
            self.backend.set_scope(root.clone());
            self.settings.root = Some(root);
        }
        self.browser.selection = self.nav.arrived(folder.clone(), &contents);
        self.browser
            .accept(self.browser.epoch, folder.clone(), contents);
        self.settings.folder = Some(folder);
        self.state = ViewerState {
            display_mode: self.settings.display_mode,
            ..Default::default()
        };
        self.loading.invalidate();
        self.backend.set_generation(self.loading.generation());
        self.backend.replace_images(Vec::new());
        self.save();
        if matches!(destination, Destination::Restore(..))
            && let Some(path) = self.nav.after_restore.take()
        {
            self.execute(ViewerCommand::ExternalFolder(path));
        }
    }
    pub fn list_selection(&self) -> Option<usize> {
        self.browser.selection
    }
    fn move_selection(&mut self, delta: isize, count: usize) {
        if count > 0 {
            self.browser.selection = Some(
                self.browser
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
            ViewerCommand::ExternalFolder(path) if !self.picking && !self.state.viewing => {
                if let Some(root) = self.settings.root.clone() {
                    self.start(Destination::External(root, path), None)
                } else if matches!(self.nav.pending, Some(Destination::Restore(..))) {
                    self.nav.after_restore = Some(path);
                } else if self.nav.pending.is_none() {
                    self.start(Destination::Root(path), None)
                }
            }
            ViewerCommand::OpenRoot(path) => self.start(Destination::Root(path), None),
            ViewerCommand::Navigate(step) if self.can_navigate(step) => {
                if let Some(path) = self
                    .settings
                    .root
                    .as_ref()
                    .and_then(|r| self.nav.target(r, step))
                {
                    self.go_to(path.to_owned(), Some(step));
                }
            }
            ViewerCommand::OpenFolder(path) => self.go_to(path, None),
            ViewerCommand::PickFolder if !self.picking => {
                self.picking = true;
                self.backend.pick_folder();
            }
            ViewerCommand::PickFolder => {}
            ViewerCommand::SelectItem(i) if i < items => self.browser.selection = Some(i),
            ViewerCommand::OpenItem(i) => {
                if let Some(c) = contents {
                    if let Some(folder) = c.folders.get(i) {
                        self.go_to(folder.clone(), None);
                    } else if let Some(index) = c.image_index(i) {
                        self.nav.pending = None;
                        self.state.selected = Some(index);
                        self.state.viewing = true;
                    }
                }
            }
            ViewerCommand::ShowList => {
                if self.state.viewing {
                    self.browser.selection = self.state.selected.map(|i| i + items - count);
                    self.state.viewing = false;
                }
            }
            ViewerCommand::Next if !self.state.viewing => self.move_selection(1, items),
            ViewerCommand::Previous if !self.state.viewing => self.move_selection(-1, items),
            ViewerCommand::Next => self.state.navigate(count, Direction::Next),
            ViewerCommand::Previous => self.state.navigate(count, Direction::Previous),
            ViewerCommand::MoveSelection(delta) => self.move_selection(delta, items),
            ViewerCommand::SetDisplayMode(mode) => {
                self.settings.display_mode = mode;
                self.state.display_mode = mode;
                self.save();
            }
            _ => {}
        }
    }
    pub fn poll(&mut self) -> Vec<ImageResult> {
        let mut images = Vec::new();
        for event in self.backend.poll() {
            match event {
                BackgroundEvent::Visited { id, result } if id == self.nav.id => {
                    self.finish_visit(result)
                }
                BackgroundEvent::Picked(path) => {
                    self.picking = false;
                    if let Some(path) = path {
                        self.execute(ViewerCommand::OpenRoot(path));
                    }
                }
                BackgroundEvent::Folder {
                    epoch,
                    path,
                    contents,
                } => self.browser.accept(epoch, path, contents),
                BackgroundEvent::Metadata { generation, images }
                    if generation == self.loading.generation() =>
                {
                    self.state.units = Some(display_units(DisplayMode::Spread, &images));
                    self.state.metadata = images;
                    self.state.metadata_pending = false;
                }
                BackgroundEvent::Image(result) if self.loading.accepts(&result.request) => {
                    images.push(result)
                }
                _ => {}
            }
        }
        if let Some(folder) = self.settings.folder.clone() {
            self.ensure_folder(folder);
        }
        if self.state.viewing
            && self.state.display_mode == DisplayMode::Spread
            && self.state.units.is_none()
            && !self.state.metadata_pending
        {
            if let Some(contents) = self.current_contents().filter(|c| !c.images.is_empty()) {
                self.state.metadata_pending = true;
                self.backend
                    .read_metadata(self.loading.generation(), contents.images.clone());
            }
        }
        images
    }
}
