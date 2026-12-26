use super::ViewerService;
use crate::{
    browsing::FolderContents,
    error::ViewerError,
    ids::Generation,
    loading::ImageRequest,
    navigation::{Destination, Visit},
    ports::{BackgroundEvent, BackgroundPort, MediaSnapshot, SettingsStore, TabPreviewRequest},
    settings::AppSettings,
};
use favum_domain::image::Image;
use std::{cell::RefCell, path::PathBuf, rc::Rc};

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Call {
    Visit(u64),
    SetScope(PathBuf),
    SetGeneration(u64),
    ScanFolder(u64, PathBuf),
    ScanCover(u64, PathBuf),
    ScanTree(u64, PathBuf),
    ReadMetadata(u64),
    ReadFrames(u64, PathBuf),
    ReplaceImages { display: usize, prefetch: usize },
    TabPreview(bool),
    OpenMedia(u64, PathBuf),
    PlayMedia,
    PauseMedia,
    SeekMedia(f64),
    StopMedia,
    SetVolume(f32),
    OpenInExplorer(PathBuf),
    PickFolder,
    Save,
}

#[derive(Default)]
pub(super) struct FakeIo {
    pub(super) calls: Vec<Call>,
    pub(super) explorer: Vec<PathBuf>,
    pub(super) events: Vec<BackgroundEvent>,
    pub(super) metadata_requests: Vec<u64>,
    pub(super) image_requests: (Vec<ImageRequest>, Vec<ImageRequest>),
    pub(super) replacements: usize,
    pub(super) scans: Vec<(u64, PathBuf)>,
    pub(super) cover_scans: Vec<(u64, PathBuf)>,
    pub(super) tree_scans: Vec<(u64, PathBuf)>,
    pub(super) outlines: Vec<(u64, PathBuf)>,
    pub(super) previews: Vec<Option<TabPreviewRequest>>,
    pub(super) media_opens: Vec<(u64, PathBuf)>,
    pub(super) media_playing: bool,
    pub(super) delay_media: bool,
    pub(super) media: MediaSnapshot,
}

impl FakeIo {
    pub(super) fn take_calls(&mut self) -> Vec<Call> {
        std::mem::take(&mut self.calls)
    }
}

impl crate::ports::EffectRunner for FakeBackend {
    fn run(&mut self, effects: Vec<crate::effect::Effect>) {
        use crate::effect::{Effect, MediaEffect};
        for effect in effects {
            match effect {
                Effect::Visit { id, destination } => self.visit(id, destination),
                Effect::OpenTab { id, destination } => self.open_tab(id, destination),
                Effect::Activate { generation, scope } => {
                    self.set_generation(generation);
                    self.replace_images(Vec::new(), Vec::new());
                    self.stop_media();
                    self.set_scope(scope);
                }
                Effect::ScanFolder { epoch, scope, path } => {
                    self.scan_folder(epoch, scope, path);
                }
                Effect::ScanCover { epoch, scope, path } => {
                    self.scan_cover(epoch, scope, path);
                }
                Effect::ScanItemMeta { epoch, scope, path } => {
                    self.scan_item_meta(epoch, scope, path);
                }
                Effect::ScanTree { epoch, scope, path } => {
                    self.scan_tree(epoch, scope, path);
                }
                Effect::ReadMetadata {
                    generation,
                    contents,
                } => {
                    self.read_metadata(generation, contents);
                }
                Effect::ReadFrames {
                    generation,
                    scope,
                    path,
                } => {
                    self.read_frames(generation, scope, path);
                }
                Effect::ReplaceImages { display, prefetch } => {
                    self.replace_images(display, prefetch);
                }
                Effect::TabPreview(request) => self.request_tab_preview(request),
                Effect::Media(media) => match media {
                    MediaEffect::Open { generation, path } => self.open_media(generation, path),
                    MediaEffect::Play => self.play_media(),
                    MediaEffect::Pause => self.pause_media(),
                    MediaEffect::Seek(seconds) => self.seek_media(seconds),
                    MediaEffect::Stop => self.stop_media(),
                    MediaEffect::SetVolume(volume) => self.set_media_volume(volume),
                },
                Effect::OpenInExplorer { scope, path } => {
                    self.open_in_explorer(scope, path);
                }
                Effect::LaunchExecutable { scope, path } => {
                    self.launch_executable(scope, path);
                }
                Effect::PickFolder => self.pick_folder(),
                Effect::Save(_) => {}
            }
        }
    }

    fn poll(&mut self) -> Vec<BackgroundEvent> {
        let mut events = BackgroundPort::poll(self);
        let snapshot = self.media_snapshot();
        if !snapshot.path.as_os_str().is_empty()
            || snapshot.ready
            || snapshot.playing
            || snapshot.error.is_some()
            || snapshot.frame_id != 0
        {
            events.push(BackgroundEvent::Media(snapshot));
        }
        events
    }
}

pub(super) struct FakeBackend(pub(super) Rc<RefCell<FakeIo>>);
impl BackgroundPort for FakeBackend {
    fn request_tab_preview(&mut self, request: Option<TabPreviewRequest>) {
        let mut io = self.0.borrow_mut();
        io.calls.push(Call::TabPreview(request.is_some()));
        io.previews.push(request);
    }
    fn visit(&mut self, id: crate::ids::VisitId, d: Destination) {
        let (root, folder) = match d {
            Destination::Root(p) => (p.clone(), p),
            Destination::Restore(r, p) => (r.clone(), p.unwrap_or(r)),
            Destination::Folder(r, p) => (r, p),
        };
        let mut io = self.0.borrow_mut();
        io.calls.push(Call::Visit(id.get()));
        io.events.push(BackgroundEvent::Visited {
            id,
            result: Ok(Visit {
                root,
                folder,
                contents: Default::default(),
            }),
        });
    }
    fn open_tab(&mut self, id: crate::ids::OpenId, d: Destination) {
        let (root, folder) = match d {
            Destination::Root(p) => (p.clone(), p),
            Destination::Restore(r, p) => (r.clone(), p.unwrap_or(r)),
            Destination::Folder(r, p) => (r, p),
        };
        let mut io = self.0.borrow_mut();
        io.calls.push(Call::Visit(id.get()));
        io.events.push(BackgroundEvent::TabOpened {
            id,
            result: Ok(Visit {
                root,
                folder,
                contents: Default::default(),
            }),
        });
    }
    fn open_in_explorer(&mut self, scope: PathBuf, path: PathBuf) {
        let mut io = self.0.borrow_mut();
        io.calls.push(Call::SetScope(scope));
        io.calls.push(Call::OpenInExplorer(path.clone()));
        io.explorer.push(path);
    }
    fn launch_executable(&mut self, scope: PathBuf, path: PathBuf) {
        let mut io = self.0.borrow_mut();
        io.calls.push(Call::SetScope(scope));
        io.calls.push(Call::OpenInExplorer(path));
    }
    fn set_scope(&mut self, path: PathBuf) {
        self.0.borrow_mut().calls.push(Call::SetScope(path));
    }
    fn pick_folder(&mut self) {
        self.0.borrow_mut().calls.push(Call::PickFolder);
    }
    fn scan_folder(&mut self, epoch: crate::ids::Epoch, scope: PathBuf, path: PathBuf) {
        let mut io = self.0.borrow_mut();
        io.calls.push(Call::SetScope(scope));
        io.calls.push(Call::ScanFolder(epoch.get(), path.clone()));
        io.scans.push((epoch.get(), path));
    }
    fn scan_cover(&mut self, epoch: crate::ids::Epoch, scope: PathBuf, path: PathBuf) {
        let mut io = self.0.borrow_mut();
        io.calls.push(Call::SetScope(scope));
        io.calls.push(Call::ScanCover(epoch.get(), path.clone()));
        io.cover_scans.push((epoch.get(), path));
    }
    fn scan_tree(&mut self, epoch: crate::ids::Epoch, scope: PathBuf, path: PathBuf) {
        let mut io = self.0.borrow_mut();
        io.calls.push(Call::SetScope(scope));
        io.calls.push(Call::ScanTree(epoch.get(), path.clone()));
        io.tree_scans.push((epoch.get(), path));
    }
    fn read_frames(&mut self, generation: Generation, scope: PathBuf, path: PathBuf) {
        let mut io = self.0.borrow_mut();
        io.calls.push(Call::SetScope(scope));
        io.calls
            .push(Call::ReadFrames(generation.get(), path.clone()));
        io.outlines.push((generation.get(), path));
    }
    fn read_metadata(
        &mut self,
        generation: Generation,
        _: std::sync::Arc<crate::browsing::FolderContents>,
    ) {
        let mut io = self.0.borrow_mut();
        io.calls.push(Call::ReadMetadata(generation.get()));
        io.metadata_requests.push(generation.get());
    }
    fn set_generation(&mut self, generation: Generation) {
        self.0
            .borrow_mut()
            .calls
            .push(Call::SetGeneration(generation.get()));
    }
    fn replace_images(&mut self, display: Vec<ImageRequest>, prefetch: Vec<ImageRequest>) {
        let mut io = self.0.borrow_mut();
        io.calls.push(Call::ReplaceImages {
            display: display.len(),
            prefetch: prefetch.len(),
        });
        io.replacements += 1;
        io.image_requests = (display, prefetch);
    }
    fn open_media(&mut self, generation: Generation, path: PathBuf) {
        let mut io = self.0.borrow_mut();
        io.calls
            .push(Call::OpenMedia(generation.get(), path.clone()));
        io.media_opens.push((generation.get(), path.clone()));
        let volume = io.media.volume;
        io.media = MediaSnapshot {
            generation,
            path,
            duration: 10.,
            ready: !io.delay_media,
            volume,
            ..Default::default()
        };
        io.media_playing = false;
    }
    fn play_media(&mut self) {
        let mut io = self.0.borrow_mut();
        io.calls.push(Call::PlayMedia);
        io.media_playing = true;
        io.media.playing = true;
    }
    fn pause_media(&mut self) {
        let mut io = self.0.borrow_mut();
        io.calls.push(Call::PauseMedia);
        io.media_playing = false;
        io.media.playing = false;
    }
    fn seek_media(&mut self, seconds: f64) {
        let mut io = self.0.borrow_mut();
        io.calls.push(Call::SeekMedia(seconds));
        io.media.position = seconds;
    }
    fn stop_media(&mut self) {
        let mut io = self.0.borrow_mut();
        io.calls.push(Call::StopMedia);
        io.media_playing = false;
        let volume = io.media.volume;
        io.media = MediaSnapshot {
            volume,
            ..Default::default()
        };
    }
    fn set_media_volume(&mut self, volume: f32) {
        let mut io = self.0.borrow_mut();
        io.calls.push(Call::SetVolume(volume));
        io.media.volume = crate::ports::clamp_volume(volume);
    }
    fn media_snapshot(&mut self) -> MediaSnapshot {
        self.0.borrow().media.clone()
    }
    fn poll(&mut self) -> Vec<BackgroundEvent> {
        std::mem::take(&mut self.0.borrow_mut().events)
    }
}
#[derive(Default)]
pub(super) struct Saved {
    pub(super) settings: AppSettings,
    pub(super) writes: usize,
    pub(super) io: Option<Rc<RefCell<FakeIo>>>,
    pub(super) fail_next_load: Option<String>,
    pub(super) fail_next_save: bool,
}
pub(super) struct FakeStore(pub(super) Rc<RefCell<Saved>>);
impl SettingsStore for FakeStore {
    fn load(&mut self) -> Result<AppSettings, ViewerError> {
        let mut s = self.0.borrow_mut();
        if let Some(err) = s.fail_next_load.take() {
            return Err(ViewerError::SettingsLoad(err));
        }
        Ok(s.settings.clone())
    }
    fn save(&mut self, settings: &AppSettings) -> Result<(), ViewerError> {
        let mut s = self.0.borrow_mut();
        if let Some(io) = &s.io {
            io.borrow_mut().calls.push(Call::Save);
        }
        if s.fail_next_save {
            s.fail_next_save = false;
            return Err(ViewerError::SettingsSave("permission denied".into()));
        }
        s.settings = settings.clone();
        s.writes += 1;
        Ok(())
    }
}
pub(super) fn setup() -> (ViewerService, Rc<RefCell<FakeIo>>, Rc<RefCell<Saved>>) {
    let io = Rc::new(RefCell::new(FakeIo::default()));
    let saved = Rc::new(RefCell::new(Saved {
        io: Some(io.clone()),
        ..Default::default()
    }));
    (
        ViewerService::new(
            Box::new(FakeBackend(io.clone())),
            Box::new(FakeStore(saved.clone())),
        ),
        io,
        saved,
    )
}
pub(super) fn folder(io: &Rc<RefCell<FakeIo>>, epoch: u64, path: &str, count: usize) {
    io.borrow_mut().events.push(BackgroundEvent::Folder {
        epoch: crate::ids::Epoch::new(epoch),
        path: path.into(),
        contents: FolderContents {
            images: (0..count)
                .map(|i| Image {
                    path: format!("{path}/{i}.png").into(),
                })
                .collect(),
            ..Default::default()
        },
    });
}
