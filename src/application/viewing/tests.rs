use super::*;
use crate::{
    application::{
        browsing::FolderContents,
        loading::ImageRequest,
        ports::{BackgroundEvent, BackgroundPort, SettingsStore},
        settings::AppSettings,
    },
    domain::{
        image::{Image, ImageList, ImageMetadata},
        viewing::DisplayMode,
    },
};
use std::{cell::RefCell, path::PathBuf, rc::Rc};

#[derive(Default)]
struct FakeIo {
    events: Vec<BackgroundEvent>,
    metadata_requests: Vec<u64>,
    image_requests: Vec<ImageRequest>,
}
struct FakeBackend(Rc<RefCell<FakeIo>>);
impl BackgroundPort for FakeBackend {
    fn open_root(&mut self, id: u64, path: PathBuf) {
        self.0.borrow_mut().events.push(BackgroundEvent::Root {
            id,
            result: Ok(path),
        });
    }
    fn pick_folder(&mut self) {}
    fn scan_folder(&mut self, _: u64, _: PathBuf) {}
    fn read_metadata(&mut self, generation: u64, _: ImageList) {
        self.0.borrow_mut().metadata_requests.push(generation);
    }
    fn set_generation(&mut self, _: u64) {}
    fn replace_images(&mut self, requests: Vec<ImageRequest>) {
        self.0.borrow_mut().image_requests = requests;
    }
    fn poll(&mut self) -> Vec<BackgroundEvent> {
        std::mem::take(&mut self.0.borrow_mut().events)
    }
}
#[derive(Default)]
struct Saved {
    settings: AppSettings,
    writes: usize,
}
struct FakeStore(Rc<RefCell<Saved>>);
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
fn setup() -> (ViewerService, Rc<RefCell<FakeIo>>, Rc<RefCell<Saved>>) {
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
fn folder(io: &Rc<RefCell<FakeIo>>, epoch: u64, path: &str, count: usize) {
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
#[test]
fn modes_are_per_folder_saved_and_restored_without_gui() {
    let (mut s, io, saved) = setup();
    s.execute(ViewerCommand::OpenRoot("root".into()));
    s.poll();
    folder(&io, 1, "root", 6);
    s.poll();
    s.execute(ViewerCommand::OpenImage(2));
    s.execute(ViewerCommand::SetDisplayMode(DisplayMode::Spread));
    s.poll();
    assert_eq!(io.borrow().metadata_requests, vec![s.generation()]);
    io.borrow_mut().events.push(BackgroundEvent::Metadata {
        generation: s.generation(),
        images: vec![
            ImageMetadata {
                width: 400,
                height: 600
            };
            6
        ],
    });
    s.poll();
    assert_eq!(s.state().current_unit(6).unwrap().images, 1..3);
    assert_eq!(s.state().metadata[1].width, 400);
    assert_eq!(s.state().metadata[1].height, 600);
    s.execute(ViewerCommand::Next);
    assert_eq!(s.state().selected, Some(3));
    s.execute(ViewerCommand::Previous);
    assert_eq!(s.state().selected, Some(1));
    s.execute(ViewerCommand::SetDisplayMode(DisplayMode::Single));
    assert_eq!(s.state().current_unit(6).unwrap().images, 1..2);
    s.execute(ViewerCommand::SetDisplayMode(DisplayMode::Spread));
    s.execute(ViewerCommand::OpenFolder("photos".into()));
    assert!(s.state().metadata.is_empty());
    assert_eq!(s.state().display_mode, DisplayMode::Single);
    assert!(!s.state().viewing);
    s.execute(ViewerCommand::OpenFolder("root".into()));
    assert_eq!(s.state().display_mode, DisplayMode::Spread);
    assert!(saved.borrow().writes >= 4);
    let restored = ViewerService::new(Box::new(FakeBackend(io)), Box::new(FakeStore(saved)));
    assert_eq!(restored.state().display_mode, DisplayMode::Spread);
}
#[test]
fn old_metadata_and_root_scans_cannot_replace_current_folder() {
    let (mut s, io, _) = setup();
    s.execute(ViewerCommand::OpenRoot("old".into()));
    s.poll();
    let old = s.generation();
    s.execute(ViewerCommand::OpenRoot("new".into()));
    s.poll();
    folder(&io, 1, "new", 99);
    folder(&io, 2, "new", 2);
    io.borrow_mut().events.push(BackgroundEvent::Metadata {
        generation: old,
        images: vec![ImageMetadata::default(); 99],
    });
    s.poll();
    assert_eq!(s.current_contents().unwrap().images.len(), 2);
    assert!(s.state().units.is_none());
    assert!(s.state().metadata.is_empty());
    s.execute(ViewerCommand::PickFolder);
    assert!(s.is_picking());
    io.borrow_mut().events.push(BackgroundEvent::Picked(None));
    s.poll();
    assert!(!s.is_picking());
    assert_eq!(s.settings().folder, Some(PathBuf::from("new")));
}

#[test]
fn prefetch_follows_exactly_one_unit_and_respects_limits() {
    let (mut s, io, _) = setup();
    s.execute(ViewerCommand::OpenRoot("root".into()));
    s.poll();
    folder(&io, 1, "root", 6);
    s.poll();
    s.execute(ViewerCommand::OpenImage(0));
    let current = |s: &ViewerService, edge| {
        s.state()
            .current_unit(6)
            .unwrap()
            .images
            .map(|i| s.request(format!("root/{i}.png").into(), edge))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        s.prefetch_requests(&current(&s, 1024)),
        vec![s.request("root/1.png".into(), 1024)]
    );
    s.execute(ViewerCommand::SetDisplayMode(DisplayMode::Spread));
    assert!(s.prefetch_requests(&current(&s, 1024)).is_empty());
    io.borrow_mut().events.push(BackgroundEvent::Metadata {
        generation: s.generation(),
        images: vec![
            ImageMetadata {
                width: 4135,
                height: 5845
            };
            6
        ],
    });
    s.poll();
    let next = s.prefetch_requests(&current(&s, 1024));
    assert_eq!(
        next,
        vec![
            s.request("root/1.png".into(), 1024),
            s.request("root/2.png".into(), 1024)
        ]
    );
    for edge in [3072, 3840, 4096] {
        assert_eq!(s.prefetch_requests(&current(&s, edge)).len(), 2);
    }
    assert!(
        s.prefetch_requests(&current(&s, 8192)).is_empty(),
        "Pair exceeds prefetch budget"
    );
    s.execute(ViewerCommand::Next);
    assert_eq!(
        current(&s, 1024),
        next,
        "Prepared pair must match navigation requests exactly"
    );
    assert_eq!(s.prefetch_requests(&next).len(), 2);
    s.execute(ViewerCommand::Next);
    assert_eq!(
        s.prefetch_requests(&current(&s, 1024)),
        vec![s.request("root/5.png".into(), 1024)]
    );
    s.execute(ViewerCommand::Next);
    assert!(s.prefetch_requests(&current(&s, 1024)).is_empty());
    s.execute(ViewerCommand::Previous);
    s.execute(ViewerCommand::PickFolder);
    assert!(s.prefetch_requests(&current(&s, 1024)).is_empty());
    io.borrow_mut().events.push(BackgroundEvent::Picked(None));
    s.poll();
    s.execute(ViewerCommand::ShowList);
    assert!(s.prefetch_requests(&current(&s, 1024)).is_empty());
}

#[test]
fn prefetch_results_are_accepted_only_while_retained() {
    use crate::application::loading::{DecodedImage, ImageResult};
    let (mut s, io, _) = setup();
    let current = s.request("current.png".into(), 1024);
    let next = s.request("next.png".into(), 1024);
    let event = || {
        BackgroundEvent::Image(ImageResult {
            request: next.clone(),
            result: Ok(DecodedImage {
                size: [1, 1],
                rgba: vec![255; 4],
            }),
        })
    };
    s.request_images(&[current.clone(), next.clone()], vec![next.clone()]);
    io.borrow_mut().events.push(event());
    assert_eq!(s.poll().len(), 1);
    s.request_images(&[current], vec![]);
    io.borrow_mut().events.push(event());
    assert!(s.poll().is_empty());
    s.request_images(std::slice::from_ref(&next), vec![]);
    s.execute(ViewerCommand::OpenFolder("other".into()));
    io.borrow_mut().events.push(event());
    assert!(s.poll().is_empty());
}
