use super::ViewerService;
use crate::{
    application::{
        browsing::FolderContents,
        loading::ImageRequest,
        navigation::{Destination, Visit},
        ports::{BackgroundEvent, BackgroundPort, MediaSnapshot, SettingsStore, TabPreviewRequest},
        settings::AppSettings,
    },
    domain::image::{Image, ImageList},
};
use std::{cell::RefCell, path::PathBuf, rc::Rc};

#[derive(Default)]
pub(super) struct FakeIo {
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
pub(super) struct FakeBackend(pub(super) Rc<RefCell<FakeIo>>);
impl BackgroundPort for FakeBackend {
    fn request_tab_preview(&mut self, request: Option<TabPreviewRequest>) {
        self.0.borrow_mut().previews.push(request);
    }
    fn visit(&mut self, id: u64, d: Destination) {
        let (root, folder) = match d {
            Destination::Root(p) => (p.clone(), p),
            Destination::Restore(r, p) => (r.clone(), p.unwrap_or(r)),
            Destination::Folder(r, p) => (r, p),
        };
        self.0.borrow_mut().events.push(BackgroundEvent::Visited {
            id,
            result: Ok(Visit {
                root,
                folder,
                contents: Default::default(),
            }),
        });
    }
    fn open_in_explorer(&mut self, path: PathBuf) {
        self.0.borrow_mut().explorer.push(path);
    }
    fn set_scope(&mut self, _: PathBuf) {}
    fn pick_folder(&mut self) {}
    fn scan_folder(&mut self, epoch: u64, path: PathBuf) {
        self.0.borrow_mut().scans.push((epoch, path));
    }
    fn scan_cover(&mut self, epoch: u64, path: PathBuf) {
        self.0.borrow_mut().cover_scans.push((epoch, path));
    }
    fn scan_tree(&mut self, epoch: u64, path: PathBuf) {
        self.0.borrow_mut().tree_scans.push((epoch, path));
    }
    fn read_frames(&mut self, generation: u64, path: PathBuf) {
        self.0.borrow_mut().outlines.push((generation, path));
    }
    fn read_metadata(&mut self, generation: u64, _: ImageList) {
        self.0.borrow_mut().metadata_requests.push(generation);
    }
    fn set_generation(&mut self, _: u64) {}
    fn replace_images(&mut self, display: Vec<ImageRequest>, prefetch: Vec<ImageRequest>) {
        let mut io = self.0.borrow_mut();
        io.replacements += 1;
        io.image_requests = (display, prefetch);
    }
    fn open_media(&mut self, generation: u64, path: PathBuf) {
        let mut io = self.0.borrow_mut();
        io.media_opens.push((generation, path.clone()));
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
        io.media_playing = true;
        io.media.playing = true;
    }
    fn pause_media(&mut self) {
        let mut io = self.0.borrow_mut();
        io.media_playing = false;
        io.media.playing = false;
    }
    fn seek_media(&mut self, seconds: f64) {
        self.0.borrow_mut().media.position = seconds;
    }
    fn stop_media(&mut self) {
        let mut io = self.0.borrow_mut();
        io.media_playing = false;
        let volume = io.media.volume;
        io.media = MediaSnapshot {
            volume,
            ..Default::default()
        };
    }
    fn set_media_volume(&mut self, volume: f32) {
        self.0.borrow_mut().media.volume = crate::application::ports::clamp_volume(volume);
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
}
pub(super) struct FakeStore(pub(super) Rc<RefCell<Saved>>);
impl SettingsStore for FakeStore {
    fn load(&mut self) -> Result<AppSettings, String> {
        Ok(self.0.borrow().settings.clone())
    }
    fn save(&mut self, settings: &AppSettings) -> Result<(), String> {
        let mut s = self.0.borrow_mut();
        s.settings = settings.clone();
        s.writes += 1;
        Ok(())
    }
}
pub(super) fn setup() -> (ViewerService, Rc<RefCell<FakeIo>>, Rc<RefCell<Saved>>) {
    let io = Rc::new(RefCell::new(FakeIo::default()));
    let saved = Rc::new(RefCell::new(Saved::default()));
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
        epoch,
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
