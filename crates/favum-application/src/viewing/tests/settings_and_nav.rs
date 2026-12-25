use super::super::harness::{FakeBackend, FakeStore, folder, setup};
use crate::{
    ports::BackgroundEvent,
    viewing::{ViewerCommand, ViewerService},
};
use favum_domain::{image::ImageMetadata, navigation::Step, viewing::DisplayMode};
use std::path::PathBuf;

#[test]
fn thumbnail_edge_is_shared_clamped_and_scales_history() {
    let (mut s, io, saved) = setup();
    assert_eq!(s.thumbnail_edge(), 224);
    let writes = saved.borrow().writes;
    s.execute(ViewerCommand::SetThumbnailEdge(100));
    assert_eq!(s.thumbnail_edge(), 224);
    assert_eq!(saved.borrow().writes, writes);
    s.execute(ViewerCommand::SetThumbnailEdge(160));
    assert_eq!(s.thumbnail_edge(), 160);
    assert_eq!(saved.borrow().settings.thumbnail_edge, 160);
    s.execute(ViewerCommand::OpenRoot("root".into()));
    s.poll();
    let pitch_160 = crate::settings::thumbnail_pitch(160);
    let pitch_320 = crate::settings::thumbnail_pitch(320);
    s.remember_offset(pitch_160);
    s.execute(ViewerCommand::OpenFolder("root/child".into()));
    s.poll();
    assert_eq!(s.restore_position().0, 0.);
    s.execute(ViewerCommand::SetThumbnailEdge(320));
    s.execute(ViewerCommand::Navigate(Step::Back));
    s.poll();
    let factor = pitch_320 / pitch_160;
    assert!((s.restore_position().0 - pitch_160 * factor).abs() < 0.01);
    assert_eq!(s.folder().cloned(), Some(PathBuf::from("root")));
    let restored = ViewerService::new(
        Box::new(FakeBackend(io)),
        Box::new(FakeStore(saved.clone())),
    );
    assert_eq!(restored.thumbnail_edge(), 320);
}
#[test]
fn nav_expand_is_exclusive_persistent_and_separate_from_selection() {
    let (mut s, io, saved) = setup();
    s.execute(ViewerCommand::OpenRoot("photos".into()));
    s.poll();
    s.execute(ViewerCommand::AddBookmark("photos/trip".into()));
    s.execute(ViewerCommand::OpenRoot("downloads".into()));
    s.poll();
    s.execute(ViewerCommand::ToggleBranch("photos".into()));
    s.execute(ViewerCommand::ToggleBranch("photos/2026".into()));
    s.execute(ViewerCommand::ToggleBranch("downloads".into()));
    assert_eq!(s.tree_open().map(PathBuf::from), Some("downloads".into()));
    assert!(!s.is_expanded(
        std::path::Path::new("photos"),
        std::path::Path::new("photos")
    ));
    assert_eq!(s.folder().cloned(), Some("downloads".into()));
    s.execute(ViewerCommand::CollapseTree);
    s.execute(ViewerCommand::OpenLibrary("photos".into()));
    s.poll();
    assert_eq!(s.folder().cloned(), Some("photos".into()));
    assert!(s.tree_open().is_none());
    s.execute(ViewerCommand::ToggleBranch("downloads".into()));
    s.execute(ViewerCommand::CloseTab(0));
    assert!(s.is_home());
    assert_eq!(s.tab_count(), 1);
    s.execute(ViewerCommand::RemoveBookmark("photos/trip".into()));
    assert!(s.is_home());
    assert_eq!(s.tab_count(), 1);
    drop(s);
    let mut restored = ViewerService::new(Box::new(FakeBackend(io)), Box::new(FakeStore(saved)));
    restored.poll();
    assert_eq!(
        restored.tree_open().map(PathBuf::from),
        Some("downloads".into())
    );
    restored.execute(ViewerCommand::ToggleBranch("photos".into()));
    assert!(!restored.is_expanded(
        std::path::Path::new("photos"),
        std::path::Path::new("photos/2026")
    ));
}
#[test]
fn seek_moves_the_viewing_unit_and_does_not_wrap() {
    let (mut s, io, _) = setup();
    s.execute(ViewerCommand::OpenRoot("root".into()));
    s.poll();
    folder(&io, 1, "root", 6);
    s.poll();
    s.execute(ViewerCommand::OpenItem(2));
    s.execute(ViewerCommand::Seek(5));
    assert_eq!(s.state().selected, Some(5));
    s.execute(ViewerCommand::Seek(0));
    assert_eq!(s.state().selected, Some(0));
    s.execute(ViewerCommand::Next);
    assert_eq!(s.state().selected, Some(1));
    s.execute(ViewerCommand::SetDisplayMode(DisplayMode::ToLeft));
    s.poll();
    io.borrow_mut().events.push(BackgroundEvent::Metadata {
        generation: crate::ids::Generation::new(s.generation()),
        images: vec![
            ImageMetadata {
                width: 400,
                height: 600
            };
            6
        ],
    });
    s.poll();
    s.execute(ViewerCommand::Seek(4));
    assert_eq!(s.state().selected, Some(3));
    s.execute(ViewerCommand::Seek(5));
    assert_eq!(s.state().selected, Some(5));
    s.execute(ViewerCommand::ShowList);
    s.execute(ViewerCommand::Seek(2));
    assert!(!s.state().viewing);
}
