use super::super::harness::{folder, setup};
use crate::{browsing::FolderContents, ids::Epoch, ports::BackgroundEvent, viewing::ViewerCommand};
use favum_domain::{image::ImageMetadata, navigation::Step};
use std::path::{Path, PathBuf};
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
        generation: crate::ids::Generation::new(old),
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
    assert_eq!(s.folder().cloned(), Some(PathBuf::from("new")));
}

#[test]
fn refresh_keeps_history_offset_and_existing_selection() {
    use favum_domain::image::Image;
    let (mut s, io, _) = setup();
    s.execute(ViewerCommand::OpenRoot("r".into()));
    s.poll();
    folder(&io, s.generation(), "r", 3);
    s.poll();
    s.remember_offset(80.);
    s.execute(ViewerCommand::Next);
    assert_eq!(s.list_selection(), Some(1));
    let before = io.borrow().scans.len();
    s.execute(ViewerCommand::RefreshFolder);
    s.execute(ViewerCommand::RefreshFolder);
    assert_eq!(io.borrow().scans.len(), before + 1);
    let epoch = Epoch::new(io.borrow().scans.last().unwrap().0);
    io.borrow_mut().events.push(BackgroundEvent::Folder {
        epoch,
        path: "r".into(),
        contents: FolderContents {
            images: vec![
                Image {
                    path: "r/9.png".into(),
                },
                Image {
                    path: "r/1.png".into(),
                },
            ],
            ..Default::default()
        },
    });
    s.poll();
    assert_eq!(s.restore_position().0, 80.);
    assert_eq!(s.list_selection(), Some(1));
    assert_eq!(s.folder().cloned(), Some(PathBuf::from("r")));
    assert!(!s.state().viewing);
}

#[test]
fn refresh_while_viewing_rejects_stale_metadata_from_before_refresh() {
    use favum_domain::{image::Image, viewing::DisplayMode};
    let (mut s, io, _) = setup();
    s.execute(ViewerCommand::OpenRoot("r".into()));
    s.poll();
    folder(&io, s.generation(), "r", 2);
    s.poll();
    s.execute(ViewerCommand::SetDisplayMode(DisplayMode::ToLeft));
    s.execute(ViewerCommand::OpenItem(0));
    let old_gen = crate::ids::Generation::new(s.generation());
    s.execute(ViewerCommand::RefreshFolder);
    let epoch = Epoch::new(io.borrow().scans.last().unwrap().0);
    io.borrow_mut().events.push(BackgroundEvent::Folder {
        epoch,
        path: "r".into(),
        contents: FolderContents {
            images: vec![
                Image {
                    path: "r/new.png".into(),
                },
                Image {
                    path: "r/0.png".into(),
                },
                Image {
                    path: "r/1.png".into(),
                },
            ],
            ..Default::default()
        },
    });
    s.poll();
    let new_gen = crate::ids::Generation::new(s.generation());
    assert_ne!(new_gen, old_gen);
    io.borrow_mut().events.push(BackgroundEvent::Metadata {
        generation: old_gen,
        images: vec![ImageMetadata::default(); 2],
    });
    s.poll();
    assert!(s.state().metadata.is_empty());
    io.borrow_mut().events.push(BackgroundEvent::Metadata {
        generation: new_gen,
        images: vec![ImageMetadata::default(); 3],
    });
    s.poll();
    assert_eq!(s.state().metadata.len(), 3);
}

#[test]
fn cover_scan_runs_up_to_eight_in_flight_without_duplicates() {
    let (mut s, io, _) = setup();
    s.execute(ViewerCommand::OpenRoot("r".into()));
    s.poll();
    folder(&io, s.generation(), "r", 1);
    s.poll();
    let scans = io.borrow().scans.len();
    s.request_cover("r/a".into());
    s.request_cover("r/a".into());
    for i in 0..8 {
        s.request_cover(format!("r/f{i}").into());
    }
    assert_eq!(io.borrow().scans.len(), scans);
    assert_eq!(io.borrow().cover_scans.len(), 8);
    assert_eq!(io.borrow().cover_scans[0].1, PathBuf::from("r/a"));
    assert_eq!(io.borrow().cover_scans[1].1, PathBuf::from("r/f0"));
    let epoch = Epoch::new(io.borrow().cover_scans[0].0);
    io.borrow_mut().events.push(BackgroundEvent::Cover {
        epoch,
        path: "r/a".into(),
        image: Some("r/a/2.png".into()),
    });
    s.poll();
    assert!(s.contents(&PathBuf::from("r/a")).is_none());
    assert_eq!(
        s.cover_image(&PathBuf::from("r/a")),
        Some(PathBuf::from("r/a/2.png"))
    );
    s.request_cover("r/a".into());
    s.request_cover("r/f7".into());
    assert_eq!(io.borrow().cover_scans.len(), 9);
    assert_eq!(io.borrow().cover_scans[8].1, PathBuf::from("r/f7"));
    let epoch = Epoch::new(io.borrow().cover_scans[1].0);
    io.borrow_mut().events.push(BackgroundEvent::Cover {
        epoch,
        path: "r/f0".into(),
        image: None,
    });
    s.poll();
    assert_eq!(s.cover_image(&PathBuf::from("r/f0")), None);
    let covers = io.borrow().cover_scans.len();
    s.request_cover("r/f0".into());
    assert_eq!(io.borrow().cover_scans.len(), covers);
}

#[test]
fn pending_covers_are_cleared_on_epoch_change() {
    let (mut s, io, _) = setup();
    s.execute(ViewerCommand::OpenRoot("r".into()));
    s.poll();
    folder(&io, s.generation(), "r", 1);
    s.poll();
    for i in 0..8 {
        s.request_cover(format!("r/f{i}").into());
    }
    assert_eq!(io.borrow().cover_scans.len(), 8);
    let old_epoch = Epoch::new(io.borrow().cover_scans[0].0);
    s.execute(ViewerCommand::OpenItem(0));
    s.execute(ViewerCommand::ShowList);
    for i in 0..8 {
        io.borrow_mut().events.push(BackgroundEvent::Cover {
            epoch: old_epoch,
            path: format!("r/f{i}").into(),
            image: Some(format!("r/f{i}/1.png").into()),
        });
    }
    s.poll();
    s.request_cover("r/f0".into());
    assert_eq!(io.borrow().cover_scans.len(), 9);
}

#[test]
fn full_folder_contents_still_supply_the_cover_and_tree() {
    use favum_domain::image::Image;
    let (mut s, io, _) = setup();
    s.execute(ViewerCommand::OpenRoot("r".into()));
    s.poll();
    let epoch = Epoch::new(s.generation());
    io.borrow_mut().events.push(BackgroundEvent::Folder {
        epoch,
        path: "r/a".into(),
        contents: FolderContents {
            folders: vec!["r/a/child".into()],
            images: vec![Image {
                path: "r/a/z.png".into(),
            }],
            ..Default::default()
        },
    });
    s.poll();
    s.ensure_tree("r/a".into());
    s.request_cover("r/a".into());
    assert!(io.borrow().tree_scans.is_empty());
    assert!(io.borrow().cover_scans.is_empty());
    assert_eq!(
        s.tree_folders(&PathBuf::from("r/a")),
        vec![PathBuf::from("r/a/child")]
    );
    assert_eq!(
        s.cover_image(&PathBuf::from("r/a")),
        Some(PathBuf::from("r/a/z.png"))
    );
}

#[test]
fn tree_expansion_keeps_folder_names_without_a_full_scan() {
    let (mut s, io, _) = setup();
    s.execute(ViewerCommand::OpenRoot("r".into()));
    s.poll();
    folder(&io, s.generation(), "r", 1);
    s.poll();
    let scans = io.borrow().scans.len();
    s.ensure_tree("r/a".into());
    s.request_cover("r/b".into());
    s.ensure_tree("r/c".into());
    assert_eq!(io.borrow().scans.len(), scans);
    assert!(io.borrow().cover_scans.is_empty());
    assert_eq!(io.borrow().tree_scans.len(), 2);
    assert_eq!(io.borrow().tree_scans[0].1, PathBuf::from("r/a"));
    assert_eq!(io.borrow().tree_scans[1].1, PathBuf::from("r/c"));
    let epoch = Epoch::new(io.borrow().tree_scans[0].0);
    io.borrow_mut().events.push(BackgroundEvent::Tree {
        epoch,
        path: "r/a".into(),
        folders: vec!["r/a/m".into(), "r/a/n".into()],
    });
    s.poll();
    assert!(s.contents(&PathBuf::from("r/a")).is_none());
    assert_eq!(
        s.tree_folders(&PathBuf::from("r/a")),
        vec![PathBuf::from("r/a/m"), PathBuf::from("r/a/n")]
    );
    let trees = io.borrow().tree_scans.len();
    s.ensure_tree("r/a".into());
    assert_eq!(io.borrow().tree_scans.len(), trees);
}

#[test]
fn bounded_history_and_branching() {
    let (mut s, _, _) = setup();
    s.execute(ViewerCommand::OpenRoot("root".into()));
    s.poll();
    assert!(!s.can_navigate(Step::Up));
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
    assert_eq!(s.folder().cloned(), Some("root".into()));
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
        *result = Err(crate::error::ViewerError::FolderUnavailable);
    }
    s.poll();
    assert_eq!(s.folder().cloned(), Some("r/b".into()));
    s.poll();
    assert_eq!(s.folder().cloned(), Some("r".into()));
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
#[test]
fn tree_parent_click_selects_without_collapsing() {
    let (mut s, _, saved) = setup();
    let parent = PathBuf::from("root/a");
    s.execute(ViewerCommand::OpenRoot("root".into()));
    s.poll();
    s.execute(ViewerCommand::OpenFolder("root/a/b".into()));
    s.poll();
    assert!(s.is_expanded(Path::new("root"), &parent));
    s.execute(ViewerCommand::OpenFolder(parent.clone()));
    s.poll();
    assert!(s.is_expanded(Path::new("root"), &parent));
    assert_eq!(saved.borrow().settings.folder.as_ref(), Some(&parent));
    s.execute(ViewerCommand::ToggleBranch(parent.clone()));
    assert!(!s.is_expanded(Path::new("root"), &parent));
    s.execute(ViewerCommand::Navigate(Step::Back));
    s.poll();
    assert!(s.is_expanded(Path::new("root"), &parent));
    s.execute(ViewerCommand::Navigate(Step::Up));
    s.poll();
    assert_eq!(s.folder(), Some(&parent));
    assert!(s.is_expanded(Path::new("root"), &parent));
}
#[test]
fn stale_tree_results_are_discarded_after_the_epoch_changes() {
    let (mut s, io, _) = setup();
    s.execute(ViewerCommand::OpenRoot("r".into()));
    s.poll();
    s.ensure_tree("r/a".into());
    let stale = Epoch::new(io.borrow().tree_scans[0].0);
    s.execute(ViewerCommand::OpenRoot("other".into()));
    s.poll();
    io.borrow_mut().events.push(BackgroundEvent::Tree {
        epoch: stale,
        path: "r/a".into(),
        folders: vec!["r/a/old".into()],
    });
    s.poll();
    assert!(s.tree_folders(&PathBuf::from("r/a")).is_empty());
    s.ensure_tree("r/a".into());
    let current = Epoch::new(io.borrow().tree_scans.last().unwrap().0);
    io.borrow_mut().events.push(BackgroundEvent::Tree {
        epoch: current,
        path: "r/a".into(),
        folders: vec!["r/a/new".into()],
    });
    s.poll();
    assert_eq!(
        s.tree_folders(&PathBuf::from("r/a")),
        vec![PathBuf::from("r/a/new")]
    );
}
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
            super::super::harness::Call::SetScope(PathBuf::from("alpha")),
            super::super::harness::Call::OpenInExplorer(PathBuf::from("alpha/sub")),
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
