use super::super::super::harness::{folder, setup};
use crate::{browsing::FolderContents, ids::Epoch, ports::BackgroundEvent, viewing::ViewerCommand};
use favum_domain::image::ImageMetadata;
use std::path::PathBuf;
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
        Some(std::path::Path::new("r/a/2.png"))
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
        Some(std::path::Path::new("r/a/z.png"))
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
