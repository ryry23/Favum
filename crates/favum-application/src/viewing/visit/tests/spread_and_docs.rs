use super::super::super::harness::{folder, setup};
use crate::{ports::BackgroundEvent, viewing::ViewerCommand};
use favum_domain::image::ImageMetadata;
use std::path::{Path, PathBuf};
#[test]
fn set_spread_cover_recomputes_units_without_reloading_metadata() {
    let (mut s, io, _) = setup();
    s.execute(ViewerCommand::OpenRoot("book".into()));
    s.poll();
    folder(&io, 1, "book", 6);
    s.poll();
    s.execute(ViewerCommand::OpenItem(0));
    s.execute(ViewerCommand::SetDisplayMode(
        favum_domain::viewing::DisplayMode::ToLeft,
    ));
    let generation = s.generation();
    io.borrow_mut().events.push(BackgroundEvent::Metadata {
        generation: crate::ids::Generation::new(generation),
        images: vec![
            ImageMetadata {
                width: 400,
                height: 600,
            };
            6
        ],
    });
    s.poll();
    assert_eq!(
        s.state()
            .units
            .as_ref()
            .unwrap()
            .iter()
            .map(|u| u.images.clone())
            .collect::<Vec<_>>(),
        vec![0..1, 1..3, 3..5, 5..6]
    );
    s.execute(ViewerCommand::SetSpreadCover(false));
    assert!(!s.spread_cover());
    assert_eq!(
        s.state()
            .units
            .as_ref()
            .unwrap()
            .iter()
            .map(|u| u.images.clone())
            .collect::<Vec<_>>(),
        vec![0..2, 2..4, 4..6]
    );
    s.execute(ViewerCommand::SetSpreadCover(true));
    assert!(s.spread_cover());
    assert_eq!(
        s.state()
            .units
            .as_ref()
            .unwrap()
            .iter()
            .map(|u| u.images.clone())
            .collect::<Vec<_>>(),
        vec![0..1, 1..3, 3..5, 5..6]
    );
}

#[test]
fn empty_or_failed_document_frames_are_not_re_requested() {
    let (mut s, io, _) = setup();
    s.execute(ViewerCommand::OpenRoot("r".into()));
    s.poll();
    folder(&io, s.generation(), "r", 0);
    if let BackgroundEvent::Folder { contents, .. } = &mut io.borrow_mut().events[0] {
        contents.documents.push("r/empty.epub".into());
    }
    s.poll();
    s.execute(ViewerCommand::OpenItem(0));
    s.poll();
    assert_eq!(io.borrow().outlines.len(), 1);
    io.borrow_mut().events.push(BackgroundEvent::Frames {
        generation: crate::ids::Generation::new(s.generation()),
        path: "r/empty.epub".into(),
        result: Ok(vec![]),
    });
    s.poll();
    s.poll();
    assert_eq!(io.borrow().outlines.len(), 1);
    assert!(s.tab_preview_target(s.active_index()).is_none());
}

#[test]
fn stale_epoch_folder_event_does_not_retarget_current_view() {
    let (mut s, io, _) = setup();
    s.execute(ViewerCommand::OpenRoot("r".into()));
    s.poll();
    folder(&io, s.generation(), "r", 2);
    s.poll();
    s.execute(ViewerCommand::OpenItem(0));
    let stale_epoch = s.generation().saturating_sub(1);
    folder(&io, stale_epoch, "r", 0);
    s.poll();
    assert!(s.state().viewing);
    assert_eq!(s.state().selected, Some(0));
}

#[test]
fn ended_media_removes_saved_position_and_nan_seek_is_ignored() {
    let (mut s, io, saved) = setup();
    s.execute(ViewerCommand::OpenRoot("r".into()));
    s.poll();
    folder(&io, s.generation(), "r", 0);
    if let BackgroundEvent::Folder { contents, .. } = &mut io.borrow_mut().events[0] {
        contents.media.push("r/a.mp4".into());
        contents.media.push("r/b.mp4".into());
    }
    s.poll();
    s.execute(ViewerCommand::OpenItem(0));
    s.poll();
    s.poll();
    s.execute(ViewerCommand::SeekMedia(0.5));
    assert_eq!(s.media().position, 5.);
    s.execute(ViewerCommand::SeekMedia(f64::NAN));
    s.execute(ViewerCommand::SeekMediaBy(f64::NAN));
    assert_eq!(s.media().position, 5.);
    assert!(
        saved
            .borrow()
            .settings
            .media_positions
            .iter()
            .any(|(p, _)| p == Path::new("r/a.mp4"))
    );
    let mut ended = s.media().clone();
    ended.ended = true;
    ended.position = ended.duration;
    ended.playing = true;
    io.borrow_mut().events.push(BackgroundEvent::Media(ended));
    s.poll();
    assert_eq!(s.media_path(), Some(&PathBuf::from("r/b.mp4")));
    assert!(
        !saved
            .borrow()
            .settings
            .media_positions
            .iter()
            .any(|(p, _)| p == Path::new("r/a.mp4"))
    );
}

#[test]
fn open_bookmark_failure_preserves_tab_root_and_home_state() {
    let (mut s, io, _) = setup();
    s.execute(ViewerCommand::OpenRoot("root".into()));
    s.poll();
    s.execute(ViewerCommand::AddBookmark("root/missing".into()));
    s.execute(ViewerCommand::CloseTab(0));
    assert!(s.is_home());
    assert_eq!(s.root(), None);

    s.execute(ViewerCommand::OpenBookmark("root/missing".into()));
    if let BackgroundEvent::Visited { result, .. } = &mut io.borrow_mut().events[0] {
        *result = Err(crate::error::ViewerError::FolderUnavailable);
    }
    s.poll();
    assert!(s.is_home());
    assert_eq!(s.root(), None);
}

#[test]
fn temp_root_background_tab_completes_after_switching_active_tab() {
    let (mut s, io, _) = setup();
    s.execute(ViewerCommand::OpenRecent("temp_root".into()));
    s.poll();
    assert_eq!(s.root(), Some(&PathBuf::from("temp_root")));

    s.execute(ViewerCommand::BackgroundLibrary("other".into()));
    s.poll();
    let count_before = s.tab_count();

    s.execute(ViewerCommand::BackgroundFolder("temp_root/sub".into()));
    // Switch active tab to "other" before background visit completes.
    let other_index = (0..s.tab_count())
        .find(|&i| s.tab_folder(i) == Some(&PathBuf::from("other")))
        .expect("other tab");
    s.execute(ViewerCommand::SelectTab(other_index));
    s.poll();
    assert_eq!(s.tab_count(), count_before + 1);
    assert!(
        (0..s.tab_count()).any(|i| s.tab_folder(i) == Some(&PathBuf::from("temp_root/sub"))),
        "background temp_root/sub tab should be added even after switching active tab"
    );
    let _ = io;
}

#[test]
fn open_in_explorer_uses_resolved_root_scope_on_home() {
    let (mut s, io, _) = setup();
    s.execute(ViewerCommand::OpenRoot("alpha".into()));
    s.poll();
    s.execute(ViewerCommand::CloseTab(0));
    assert_eq!(s.root(), None);

    io.borrow_mut().take_calls();
    s.execute(ViewerCommand::OpenInExplorer("alpha/sub".into()));
    let calls = io.borrow_mut().take_calls();
    assert_eq!(
        calls,
        vec![
            super::super::super::harness::Call::SetScope(PathBuf::from("alpha")),
            super::super::super::harness::Call::OpenInExplorer(PathBuf::from("alpha/sub")),
        ]
    );
}

#[test]
fn refresh_folder_resets_spread_metadata_while_viewing_image() {
    let (mut s, io, _) = setup();
    s.execute(ViewerCommand::OpenRoot("r".into()));
    s.poll();
    folder(&io, s.generation(), "r", 2);
    s.poll();
    s.execute(ViewerCommand::OpenItem(0));
    s.execute(ViewerCommand::SetDisplayMode(
        favum_domain::viewing::DisplayMode::ToLeft,
    ));
    let generation = s.generation();
    io.borrow_mut().events.push(BackgroundEvent::Metadata {
        generation: crate::ids::Generation::new(generation),
        images: vec![
            ImageMetadata {
                width: 400,
                height: 600,
            };
            2
        ],
    });
    s.poll();
    assert!(s.state().units.is_some());

    s.execute(ViewerCommand::RefreshFolder);
    folder(&io, s.generation(), "r", 2);
    s.poll();
    assert!(s.state().units.is_none());
    assert!(s.state().metadata.is_empty());
}
