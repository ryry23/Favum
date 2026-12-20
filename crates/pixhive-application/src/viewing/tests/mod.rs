mod errors;
mod favorites;
mod navigation;
mod ordering;
mod picking;

use super::{
    ViewerCommand, ViewerService,
    harness::{FakeBackend, FakeStore, folder, setup},
};
use crate::ports::BackgroundEvent;
use pixhive_domain::{image::ImageMetadata, navigation::Step, viewing::DisplayMode};
use std::path::PathBuf;
#[test]
fn mode_survives_folder_changes_and_restart() {
    let (mut s, io, saved) = setup();
    s.execute(ViewerCommand::OpenRoot("root".into()));
    s.poll();
    folder(&io, 1, "root", 6);
    s.poll();
    s.execute(ViewerCommand::OpenItem(2));
    s.execute(ViewerCommand::SetDisplayMode(DisplayMode::ToLeft));
    s.poll();
    assert_eq!(io.borrow().metadata_requests, vec![s.generation()]);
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
    assert_eq!(
        s.state().current_unit(s.display_mode(), 6).unwrap().images,
        1..3
    );
    assert_eq!(s.state().metadata[1].width, 400);
    assert_eq!(s.state().metadata[1].height, 600);
    s.execute(ViewerCommand::Next);
    assert_eq!(s.state().selected, Some(3));
    s.execute(ViewerCommand::Previous);
    assert_eq!(s.state().selected, Some(1));
    s.execute(ViewerCommand::SetDisplayMode(DisplayMode::Single));
    assert_eq!(
        s.state().current_unit(s.display_mode(), 6).unwrap().images,
        1..2
    );
    s.execute(ViewerCommand::SetDisplayMode(DisplayMode::ToLeft));
    s.execute(ViewerCommand::ShowList);
    s.execute(ViewerCommand::OpenFolder("root/photos".into()));
    s.poll();
    assert!(s.state().metadata.is_empty());
    assert_eq!(s.display_mode(), DisplayMode::ToLeft);
    assert!(!s.state().viewing);
    s.execute(ViewerCommand::OpenFolder("root".into()));
    s.poll();
    assert_eq!(s.display_mode(), DisplayMode::ToLeft);
    assert!(saved.borrow().writes >= 4);
    let restored = ViewerService::new(Box::new(FakeBackend(io)), Box::new(FakeStore(saved)));
    assert_eq!(restored.display_mode(), DisplayMode::ToLeft);
    let mut restored = restored;
    restored.execute(ViewerCommand::OpenFolder("new".into()));
    assert_eq!(restored.display_mode(), DisplayMode::ToLeft);
    restored.execute(ViewerCommand::SetDisplayMode(DisplayMode::Single));
    restored.execute(ViewerCommand::OpenFolder("root".into()));
    assert_eq!(restored.display_mode(), DisplayMode::Single);
}
#[test]
fn missing_images_are_split_into_display_and_prefetch_in_order() {
    let (mut s, io, _) = setup();
    let [a, b, c, d] =
        ["a", "b", "c", "d"].map(|n| s.request(format!("{n}.png").into(), 1024, 1024));
    let wanted = [a.clone(), b.clone(), c.clone(), d.clone()];
    s.request_images(
        &wanted,
        &[b.clone(), a.clone()],
        vec![d.clone(), a.clone(), c.clone(), b.clone()],
    );
    assert_eq!(io.borrow().image_requests, (vec![a, b], vec![d, c]));
    s.execute(ViewerCommand::OpenRoot("other".into()));
    s.poll();
    assert_eq!(io.borrow().image_requests, (vec![], vec![]));
}

#[test]
fn prefetch_results_are_accepted_only_while_retained() {
    use crate::loading::{DecodedImage, ImageResult};
    let (mut s, io, _) = setup();
    let current = s.request("current.png".into(), 1024, 1024);
    let next = s.request("next.png".into(), 1024, 1024);
    let event = || {
        BackgroundEvent::Image(ImageResult {
            request: next.clone(),
            result: Ok(DecodedImage::rgba([1, 1], vec![255; 4])),
        })
    };
    let pair = [current.clone(), next.clone()];
    s.request_images(&pair, &pair[..1], vec![next.clone()]);
    let replacements = io.borrow().replacements;
    s.request_images(&pair, &pair[..1], vec![next.clone()]);
    assert_eq!(io.borrow().replacements, replacements);
    io.borrow_mut().events.push(event());
    assert_eq!(s.poll().len(), 1);
    s.request_images(&pair[..1], &pair[..1], vec![]);
    io.borrow_mut().events.push(event());
    assert!(s.poll().is_empty());
    s.request_images(std::slice::from_ref(&next), &[], vec![]);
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
    assert_eq!(s.tab_count(), 1);
    s.execute(ViewerCommand::Previous);
    assert_eq!(s.state().selected, Some(5));
    s.execute(ViewerCommand::Next);
    assert_eq!(s.state().selected, Some(0));
    s.execute(ViewerCommand::ShowList);
    assert!(!s.state().viewing);
    s.execute(ViewerCommand::Previous);
    assert_eq!(s.list_selection(), Some(0));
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
    s.execute(ViewerCommand::Previous);
    assert_eq!(s.folder().cloned(), Some("root".into()));
    s.execute(ViewerCommand::Next);
    assert_eq!(s.list_selection(), Some(1));
    s.execute(ViewerCommand::OpenItem(1));
    assert_eq!(s.tab_count(), 1);
    assert_eq!(s.state().selected, Some(0));
    s.execute(ViewerCommand::Previous);
    assert_eq!(s.state().selected, Some(1));
    s.execute(ViewerCommand::ShowList);
    assert!(!s.state().viewing);
    assert_eq!(s.list_selection(), Some(2));
    s.execute(ViewerCommand::MoveSelection(-1));
    assert_eq!(s.list_selection(), Some(1));
    s.execute(ViewerCommand::OpenItem(0));
    s.poll();
    assert_eq!(s.folder().cloned(), Some("root/sub".into()));
    assert_eq!(s.list_selection(), None);
    assert!(!s.state().viewing);
}
#[test]
fn explorer_opens_only_the_target_without_navigating() {
    let (mut s, io, _) = setup();
    s.execute(ViewerCommand::OpenRoot("root".into()));
    s.poll();
    let generation = s.generation();
    for path in ["root/sub", "root/../outside", "other"] {
        s.execute(ViewerCommand::OpenInExplorer(path.into()));
    }
    assert_eq!(io.borrow().explorer, vec![PathBuf::from("root/sub")]);
    assert_eq!(s.folder().cloned(), Some("root".into()));
    assert!(!s.can_navigate(Step::Back));
    assert_eq!(s.generation(), generation);
}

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
    s.remember_offset(172.);
    s.execute(ViewerCommand::OpenFolder("root/child".into()));
    s.poll();
    assert_eq!(s.restore_position().0, 0.);
    s.execute(ViewerCommand::SetThumbnailEdge(320));
    s.execute(ViewerCommand::Navigate(Step::Back));
    s.poll();
    let factor = 332. / 172.;
    assert!((s.restore_position().0 - 172. * factor).abs() < 0.01);
    assert_eq!(s.folder().cloned(), Some(PathBuf::from("root")));
    let restored = ViewerService::new(
        Box::new(FakeBackend(io)),
        Box::new(FakeStore(saved.clone())),
    );
    assert_eq!(restored.thumbnail_edge(), 320);
}
#[test]
fn nav_expand_is_exclusive_persistent_and_separate_from_selection() {
    use crate::settings::NavGroup;
    let (mut s, io, saved) = setup();
    s.execute(ViewerCommand::OpenRoot("photos".into()));
    s.poll();
    s.execute(ViewerCommand::AddFavorite("photos/trip".into()));
    s.execute(ViewerCommand::OpenRoot("downloads".into()));
    s.poll();
    s.execute(ViewerCommand::ToggleBranch {
        group: NavGroup::Opened,
        path: "photos".into(),
    });
    s.execute(ViewerCommand::ToggleBranch {
        group: NavGroup::Opened,
        path: "photos/2026".into(),
    });
    s.execute(ViewerCommand::ToggleBranch {
        group: NavGroup::Opened,
        path: "downloads".into(),
    });
    assert_eq!(s.tree_open().map(PathBuf::from), Some("downloads".into()));
    assert!(!s.is_expanded(
        NavGroup::Opened,
        std::path::Path::new("photos"),
        std::path::Path::new("photos")
    ));
    s.execute(ViewerCommand::ToggleBranch {
        group: NavGroup::Favorites,
        path: "photos/trip".into(),
    });
    assert!(s.is_expanded(
        NavGroup::Favorites,
        std::path::Path::new("photos/trip"),
        std::path::Path::new("photos/trip")
    ));
    assert_eq!(s.folder().cloned(), Some("downloads".into()));
    s.execute(ViewerCommand::CollapseTree(NavGroup::Opened));
    s.execute(ViewerCommand::OpenOpened("photos".into()));
    s.poll();
    assert_eq!(s.folder().cloned(), Some("photos".into()));
    assert!(s.tree_open().is_none());
    s.execute(ViewerCommand::ToggleBranch {
        group: NavGroup::Opened,
        path: "downloads".into(),
    });
    s.execute(ViewerCommand::OpenFavoritesIndex);
    assert!(s.favorites_list());
    assert_eq!(s.tab_count(), 1);
    s.execute(ViewerCommand::RemoveFavorite("photos/trip".into()));
    assert!(s.favorites_list());
    assert_eq!(s.tab_count(), 1);
    drop(s);
    let mut restored = ViewerService::new(Box::new(FakeBackend(io)), Box::new(FakeStore(saved)));
    restored.poll();
    assert_eq!(
        restored.tree_open().map(PathBuf::from),
        Some("downloads".into())
    );
    restored.execute(ViewerCommand::ToggleBranch {
        group: NavGroup::Opened,
        path: "photos".into(),
    });
    assert!(restored.is_expanded(
        NavGroup::Opened,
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
#[test]
fn volume_is_shared_and_restored_after_restart() {
    let (mut s, io, saved) = setup();
    s.execute(ViewerCommand::OpenRoot("root".into()));
    s.poll();
    folder(&io, s.generation(), "root", 1);
    if let BackgroundEvent::Folder { contents, .. } = &mut io.borrow_mut().events[0] {
        contents.media.push("root/clip.mp4".into());
    }
    s.poll();
    s.execute(ViewerCommand::OpenItem(0));
    s.poll();
    s.execute(ViewerCommand::SetVolume(0.35));
    assert_eq!(s.media().volume, 0.35);
    assert_eq!(saved.borrow().settings.volume, 0.35);
    let mut restored = ViewerService::new(
        Box::new(FakeBackend(io.clone())),
        Box::new(FakeStore(saved)),
    );
    assert_eq!(io.borrow().media.volume, 0.35);
    restored.execute(ViewerCommand::OpenRoot("root".into()));
    restored.poll();
    folder(&io, restored.generation(), "root", 1);
    if let BackgroundEvent::Folder { contents, .. } = &mut io.borrow_mut().events[0] {
        contents.media.push("root/clip.mp4".into());
    }
    restored.poll();
    restored.execute(ViewerCommand::OpenItem(0));
    restored.poll();
    assert_eq!(restored.media().volume, 0.35);
}

#[test]
fn media_steps_keep_history_and_play_only_after_ready() {
    use pixhive_domain::viewing::Direction::{Next, Previous};
    let (mut s, io, _) = setup();
    s.execute(ViewerCommand::OpenRoot("r".into()));
    s.poll();
    folder(&io, s.generation(), "r", 2);
    if let BackgroundEvent::Folder { contents, .. } = &mut io.borrow_mut().events[0] {
        contents
            .media
            .extend([PathBuf::from("r/a.wav"), PathBuf::from("r/b.mp4")]);
    }
    s.poll();
    s.execute(ViewerCommand::OpenItem(0));
    s.poll();
    assert!(!s.can_step_media(Previous));
    assert!(s.can_step_media(Next));
    s.execute(ViewerCommand::StepMedia(Previous));
    s.poll();
    assert_eq!(io.borrow().media_opens.len(), 1);
    s.execute(ViewerCommand::StepMedia(Next));
    s.poll();
    assert!(!s.media().playing);
    assert!(!s.can_step_media(Next));
    assert_eq!(s.media_path(), Some(&PathBuf::from("r/b.mp4")));
    s.execute(ViewerCommand::SetVolume(0.35));
    s.execute(ViewerCommand::ToggleMute);
    assert_eq!(s.media().volume, 0.);
    s.execute(ViewerCommand::ToggleMute);
    assert_eq!(s.media().volume, 0.35);
    s.execute(ViewerCommand::ToggleMute);
    s.execute(ViewerCommand::SetVolume(0.25));
    s.execute(ViewerCommand::TogglePlayback);
    s.execute(ViewerCommand::StepMedia(Previous));
    assert!(!io.borrow().media_playing);
    io.borrow_mut().delay_media = true;
    s.poll();
    assert!(!io.borrow().media_playing);
    io.borrow_mut().media.ready = true;
    io.borrow_mut().delay_media = false;
    s.poll();
    assert!(io.borrow().media_playing);
    assert!(s.media().playing);
    assert_eq!(s.media().volume, 0.25);
    assert_eq!(s.media().position, 0.);
    assert!(s.can_navigate(Step::Back));
    s.execute(ViewerCommand::ShowList);
    s.poll();
    assert!(!s.viewing_media());
    s.execute(ViewerCommand::BackgroundItem(0));
    s.execute(ViewerCommand::SelectTab(1));
    s.poll();
    s.execute(ViewerCommand::StepMedia(Next));
    s.poll();
    assert!(!s.can_navigate(Step::Back));
}

#[test]
fn media_auto_next_on_natural_end_only() {
    let open_two_media = || {
        let (mut s, io, _) = setup();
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
        (s, io)
    };

    // 1. Playing file ends -> moves to next file and autoplays when ready.
    {
        let (mut s, io) = open_two_media();
        {
            let mut b = io.borrow_mut();
            b.media.generation = crate::ids::Generation::new(s.generation());
            b.media.path = "r/a.mp4".into();
            b.media.ready = true;
            b.media.duration = 10.;
            b.media.playing = true;
        }
        s.poll();
        assert_eq!(s.media_path(), Some(&PathBuf::from("r/a.mp4")));
        assert!(s.media().playing);

        {
            let mut b = io.borrow_mut();
            b.media.position = 10.;
            b.media.playing = false;
            b.media.ended = true;
        }
        s.poll();
        assert_eq!(s.media_path(), Some(&PathBuf::from("r/b.mp4")));

        {
            let mut b = io.borrow_mut();
            b.media.generation = crate::ids::Generation::new(s.generation());
            b.media.path = "r/b.mp4".into();
            b.media.ready = true;
            b.media.duration = 12.;
            b.media.position = 0.;
            b.media.playing = false;
            b.media.ended = false;
        }
        s.poll();
        assert!(s.media().playing);
    }

    // 2. Last file ends -> stays on last file and stops.
    {
        let (mut s, io) = open_two_media();
        s.execute(ViewerCommand::StepMedia(
            pixhive_domain::viewing::Direction::Next,
        ));
        s.poll();
        assert_eq!(s.media_path(), Some(&PathBuf::from("r/b.mp4")));
        {
            let mut b = io.borrow_mut();
            b.media.generation = crate::ids::Generation::new(s.generation());
            b.media.path = "r/b.mp4".into();
            b.media.ready = true;
            b.media.duration = 12.;
            b.media.playing = true;
        }
        s.poll();
        {
            let mut b = io.borrow_mut();
            b.media.position = 12.;
            b.media.playing = false;
            b.media.ended = true;
        }
        s.poll();
        assert_eq!(s.media_path(), Some(&PathBuf::from("r/b.mp4")));
        assert!(!s.media().playing);
    }

    // 3. Paused file reporting ended=true -> does not advance.
    {
        let (mut s, io) = open_two_media();
        {
            let mut b = io.borrow_mut();
            b.media.generation = crate::ids::Generation::new(s.generation());
            b.media.path = "r/a.mp4".into();
            b.media.ready = true;
            b.media.duration = 10.;
            b.media.playing = false;
            b.media.ended = true;
        }
        s.poll();
        assert_eq!(s.media_path(), Some(&PathBuf::from("r/a.mp4")));
        assert!(!s.media().playing);
    }

    // 4. Error with ended=true -> does not advance.
    {
        let (mut s, io) = open_two_media();
        {
            let mut b = io.borrow_mut();
            b.media.generation = crate::ids::Generation::new(s.generation());
            b.media.path = "r/a.mp4".into();
            b.media.ready = true;
            b.media.duration = 10.;
            b.media.playing = true;
        }
        s.poll();
        {
            let mut b = io.borrow_mut();
            b.media.position = 10.;
            b.media.playing = false;
            b.media.ended = true;
            b.media.error = Some(crate::error::ViewerError::PlaybackUnavailable);
        }
        s.poll();
        assert_eq!(s.media_path(), Some(&PathBuf::from("r/a.mp4")));
        assert!(!s.media().playing);
        assert_eq!(s.error().as_deref(), Some("再生できません。"));
    }
}
