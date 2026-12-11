use super::ViewerState;
use crate::{
    application::{
        browsing::{BrowserState, FolderContents},
        loading::{ImageRequest, ImageResult, LoadingCoordinator},
        ports::{BackgroundEvent, BackgroundPort, SettingsStore},
        settings::{AppSettings, FolderSettings},
    },
    domain::viewing::{Direction, DisplayMode, display_units},
};
use std::{path::PathBuf, sync::Arc};

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum ViewerCommand {
    OpenRoot(PathBuf),
    OpenFolder(PathBuf),
    PickFolder,
    SelectImage(usize),
    OpenImage(usize),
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
    root_request: u64,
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
        let (settings, error) = match store.load() {
            Ok(s) => (s, None),
            Err(e) => (AppSettings::default(), Some(e)),
        };
        let state = ViewerState {
            display_mode: settings.display_mode(),
            ..Default::default()
        };
        Self {
            state,
            settings,
            error,
            picking: false,
            browser: Default::default(),
            loading: Default::default(),
            backend,
            store,
            root_request: 0,
        }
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
    /// Forward-only prefetch: one display unit, at most 64 MiB of RGBA textures.
    /// The square estimate deliberately overestimates portrait/landscape output.
    pub fn prefetch_requests(&self, current: &[ImageRequest]) -> Vec<ImageRequest> {
        const PREFETCH_BYTES: u64 = 64 * 1024 * 1024;
        if !self.state.viewing || self.picking || current.is_empty() {
            return Vec::new();
        }
        let Some(contents) = self.current_contents() else {
            return Vec::new();
        };
        let Some(unit) = self.state.current_unit(contents.images.len()) else {
            return Vec::new();
        };
        let edge = current[0].edge;
        let expected: Vec<_> = unit
            .images
            .clone()
            .map(|i| self.request(contents.images[i].path.clone(), edge))
            .collect();
        if current != expected {
            return Vec::new();
        }
        let next = if self.state.display_mode == DisplayMode::Spread {
            let Some(units) = &self.state.units else {
                return Vec::new();
            };
            units
                .iter()
                .find(|u| u.images.start == unit.images.end)
                .map(|u| u.images.clone())
        } else {
            (unit.images.end < contents.images.len())
                .then_some(unit.images.end..unit.images.end + 1)
        };
        let Some(next) = next else {
            return Vec::new();
        };
        let bytes = u64::from(edge)
            .saturating_mul(u64::from(edge))
            .saturating_mul(4)
            .saturating_mul(next.len() as u64);
        if bytes > PREFETCH_BYTES {
            return Vec::new();
        }
        next.map(|i| self.request(contents.images[i].path.clone(), edge))
            .collect()
    }
    pub fn save(&mut self) {
        self.error = self.store.save(&self.settings).err();
    }
    fn change_folder(&mut self, folder: PathBuf) {
        self.settings.folder = Some(folder);
        self.state = ViewerState {
            display_mode: self.settings.display_mode(),
            ..Default::default()
        };
        self.loading.invalidate();
        self.backend.set_generation(self.loading.generation());
        self.backend.replace_images(Vec::new());
        self.save();
    }
    pub fn execute(&mut self, command: ViewerCommand) {
        let count = self.current_contents().map_or(0, |c| c.images.len());
        match command {
            ViewerCommand::OpenRoot(path) => {
                self.root_request += 1;
                self.backend.open_root(self.root_request, path);
            }
            ViewerCommand::OpenFolder(path) => self.change_folder(path),
            ViewerCommand::PickFolder if !self.picking => {
                self.picking = true;
                self.backend.pick_folder();
            }
            ViewerCommand::PickFolder => {}
            ViewerCommand::SelectImage(i) if i < count => self.state.selected = Some(i),
            ViewerCommand::OpenImage(i) if i < count => {
                self.state.selected = Some(i);
                self.state.viewing = true;
            }
            ViewerCommand::ShowList => self.state.viewing = false,
            ViewerCommand::Next => self.state.navigate(count, Direction::Next),
            ViewerCommand::Previous => self.state.navigate(count, Direction::Previous),
            ViewerCommand::MoveSelection(delta) if count > 0 => {
                self.state.selected = Some(
                    self.state
                        .selected
                        .unwrap_or(0)
                        .saturating_add_signed(delta)
                        .min(count - 1),
                );
            }
            ViewerCommand::SetDisplayMode(mode) => {
                if let Some(folder) = &self.settings.folder {
                    self.settings
                        .folders
                        .insert(folder.clone(), FolderSettings { display_mode: mode });
                    self.state.display_mode = mode;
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
                BackgroundEvent::Root { id, result } if id == self.root_request => match result {
                    Ok(path) => {
                        self.browser.reset();
                        self.settings.root = Some(path.clone());
                        self.change_folder(path);
                    }
                    Err(e) => self.error = Some(e),
                },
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
