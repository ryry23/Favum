use super::*;
use crate::{
    application::navigation::{Destination, Visit},
    domain::navigation::Step,
};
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
    fn visit(&mut self, id: u64, d: Destination) {
        let (root, folder) = match d {
            Destination::Root(p) => (p.clone(), p),
            Destination::Restore(r, p) => (r.clone(), p.unwrap_or(r)),
            Destination::External(r, p) | Destination::Folder(r, p) => (r, p),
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
    fn set_scope(&mut self, _: PathBuf) {}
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
fn mode_survives_folder_changes_and_restart() {
    let (mut s, io, saved) = setup();
    s.execute(ViewerCommand::OpenRoot("root".into()));
    s.poll();
    folder(&io, 1, "root", 6);
    s.poll();
    s.execute(ViewerCommand::OpenItem(2));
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
    s.execute(ViewerCommand::ShowList);
    s.execute(ViewerCommand::OpenFolder("root/photos".into()));
    s.poll();
    assert!(s.state().metadata.is_empty());
    assert_eq!(s.state().display_mode, DisplayMode::Spread);
    assert!(!s.state().viewing);
    s.execute(ViewerCommand::OpenFolder("root".into()));
    s.poll();
    assert_eq!(s.state().display_mode, DisplayMode::Spread);
    assert!(saved.borrow().writes >= 4);
    let restored = ViewerService::new(Box::new(FakeBackend(io)), Box::new(FakeStore(saved)));
    assert_eq!(restored.state().display_mode, DisplayMode::Spread);
    let mut restored = restored;
    restored.execute(ViewerCommand::OpenFolder("new".into()));
    assert_eq!(restored.state().display_mode, DisplayMode::Spread);
    restored.execute(ViewerCommand::SetDisplayMode(DisplayMode::Single));
    restored.execute(ViewerCommand::OpenFolder("root".into()));
    assert_eq!(restored.state().display_mode, DisplayMode::Single);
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
    s.execute(ViewerCommand::OpenRoot("other".into()));
    io.borrow_mut().events.push(event());
    assert!(s.poll().is_empty());
}

#[test]
fn single_image_navigation_wraps_only_while_viewing() {
    let (mut s, io, _) = setup();
    s.execute(ViewerCommand::OpenRoot("root".into()));
    s.poll();
    folder(&io, 1, "root", 6);
    s.poll();
    s.execute(ViewerCommand::OpenItem(0));
    s.execute(ViewerCommand::Previous);
    assert_eq!(s.state().selected, Some(5));
    s.execute(ViewerCommand::Next);
    assert_eq!(s.state().selected, Some(0));
    s.execute(ViewerCommand::ShowList);
    s.execute(ViewerCommand::Previous);
    assert_eq!(s.state().selected, Some(0));
}
#[test]
fn mixed_grid_keeps_image_navigation_separate() {
    let (mut s, io, _) = setup();
    s.execute(ViewerCommand::OpenRoot("root".into()));
    s.poll();
    folder(&io, 1, "root", 2);
    if let BackgroundEvent::Folder { contents, .. } = &mut io.borrow_mut().events[0] {
        contents.folders.push("root/sub".into());
    }
    s.poll();
    s.execute(ViewerCommand::SelectItem(0));
    assert_eq!(s.settings().folder, Some("root".into()));
    s.execute(ViewerCommand::Next);
    assert_eq!(s.list_selection(), Some(1));
    s.execute(ViewerCommand::OpenItem(1));
    assert_eq!(s.state().selected, Some(0));
    s.execute(ViewerCommand::Previous);
    assert_eq!(s.state().selected, Some(1));
    s.execute(ViewerCommand::ShowList);
    assert_eq!(s.list_selection(), Some(2));
    s.execute(ViewerCommand::MoveSelection(-2));
    assert_eq!(s.list_selection(), Some(0));
    s.execute(ViewerCommand::OpenItem(0));
    s.poll();
    assert_eq!(s.settings().folder, Some("root/sub".into()));
    assert_eq!(s.list_selection(), None);
    assert!(!s.state().viewing);
}
#[test]
fn bounded_history_and_branching() {
    let (mut s, _, _) = setup();
    s.execute(ViewerCommand::OpenRoot("root".into()));
    s.poll();
    assert!(!s.can_navigate(Step::Up));
    s.execute(ViewerCommand::OpenFolder("root/../out".into()));
    s.poll();
    assert!(!s.can_navigate(Step::Back));
    s.remember_offset(355.);
    s.execute(ViewerCommand::OpenFolder("root/a".into()));
    s.poll();
    assert!(s.can_navigate(Step::Up));
    s.execute(ViewerCommand::Navigate(Step::Back));
    s.poll();
    assert_eq!(s.restore_position(), (355., false));
    assert!(s.can_navigate(Step::Forward));
    s.execute(ViewerCommand::Navigate(Step::Forward));
    s.poll();
    s.execute(ViewerCommand::Navigate(Step::Up));
    s.poll();
    assert_eq!(s.settings().folder, Some("root".into()));
    assert!(s.can_navigate(Step::Back));
    s.execute(ViewerCommand::Navigate(Step::Back));
    s.poll();
    s.execute(ViewerCommand::OpenFolder("root/b".into()));
    s.poll();
    assert!(!s.can_navigate(Step::Forward));
    s.execute(ViewerCommand::OpenRoot("replacement".into()));
    s.poll();
    assert!(!s.can_navigate(Step::Back));
}
#[test]
fn invalid_history_is_skipped_and_stale_visits_are_ignored() {
    let (mut s, io, _) = setup();
    s.execute(ViewerCommand::OpenRoot("r".into()));
    s.poll();
    s.execute(ViewerCommand::OpenFolder("r/old".into()));
    s.execute(ViewerCommand::OpenFolder("r/a".into()));
    s.poll();
    s.execute(ViewerCommand::OpenFolder("r/b".into()));
    s.poll();
    s.execute(ViewerCommand::Navigate(Step::Back));
    if let BackgroundEvent::Visited { result, .. } = &mut io.borrow_mut().events[0] {
        *result = Err("deleted".into());
    }
    s.poll();
    assert_eq!(s.settings().folder, Some("r/b".into()));
    s.poll();
    assert_eq!(s.settings().folder, Some("r".into()));
    assert!(!s.can_navigate(Step::Back));
    s.execute(ViewerCommand::PickFolder);
    assert!(!s.can_navigate(Step::Forward));
}
#[test]
fn up_and_back_select_by_path_after_reordering() {
    let (mut s, io, _) = setup();
    s.execute(ViewerCommand::OpenRoot("r".into()));
    if let BackgroundEvent::Visited { result: Ok(v), .. } = &mut io.borrow_mut().events[0] {
        v.contents.folders.push("r/b".into());
    }
    s.poll();
    s.execute(ViewerCommand::SelectItem(0));
    s.execute(ViewerCommand::OpenItem(0));
    s.poll();
    for step in [Step::Back, Step::Up] {
        s.execute(ViewerCommand::Navigate(step));
        if let BackgroundEvent::Visited { result: Ok(v), .. } = &mut io.borrow_mut().events[0] {
            v.contents.folders = vec!["r/a".into(), "r/b".into()];
        }
        s.poll();
        assert_eq!(s.list_selection(), Some(1));
        assert_eq!(s.restore_position().1, step == Step::Up);
        s.execute(ViewerCommand::Navigate(Step::Forward));
        s.poll();
    }
}
