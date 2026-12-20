use super::super::{
    ViewerCommand,
    harness::{Call, folder, setup},
};
use crate::{ports::BackgroundEvent, settings::NavGroup};
use pixhive_domain::{navigation::Step, viewing::DisplayMode};
use std::path::PathBuf;

fn count_saves(calls: &[Call]) -> usize {
    calls.iter().filter(|c| **c == Call::Save).count()
}

#[test]
fn open_root_activates_context_before_scanning_folder() {
    let (mut s, io, _) = setup();
    io.borrow_mut().take_calls();

    s.execute(ViewerCommand::OpenRoot("root".into()));
    assert_eq!(io.borrow_mut().take_calls(), vec![Call::Visit(1)]);

    // Visited arrives with empty FolderContents, which already fills `browser.contents`,
    // so `settle()` does not issue a redundant `ScanFolder` until `RefreshFolder` or an uncached child is requested.
    s.poll();
    let calls = io.borrow_mut().take_calls();
    assert_eq!(
        calls,
        vec![
            Call::SetGeneration(1),
            Call::ReplaceImages {
                display: 0,
                prefetch: 0
            },
            Call::StopMedia,
            Call::SetScope("root".into()),
            Call::Save,
        ]
    );

    s.execute(ViewerCommand::RefreshFolder);
    assert_eq!(
        io.borrow_mut().take_calls(),
        vec![
            Call::SetScope("root".into()),
            Call::ScanFolder(1, "root".into()),
        ]
    );

    // When `ensure_folder` runs during `settle()` after an uncached arrival (or explicit refresh),
    // `SetGeneration`, `ReplaceImages(empty)`, `StopMedia`, and `SetScope` have all occurred before `ScanFolder`.
    io.borrow_mut().take_calls();
    s.execute(ViewerCommand::OpenRoot("next".into()));
    s.poll();
    s.ensure_folder("next/sub".into());
    let sequence = io.borrow_mut().take_calls();
    let visit_pos = sequence
        .iter()
        .position(|c| matches!(c, Call::Visit(_)))
        .unwrap();
    let gen_pos = sequence
        .iter()
        .position(|c| matches!(c, Call::SetGeneration(_)))
        .unwrap();
    let replace_pos = sequence
        .iter()
        .position(|c| {
            matches!(
                c,
                Call::ReplaceImages {
                    display: 0,
                    prefetch: 0
                }
            )
        })
        .unwrap();
    let stop_pos = sequence.iter().position(|c| *c == Call::StopMedia).unwrap();
    let scope_pos = sequence
        .iter()
        .position(|c| *c == Call::SetScope("next".into()))
        .unwrap();
    let scan_pos = sequence
        .iter()
        .position(|c| matches!(c, Call::ScanFolder(_, _)))
        .unwrap();
    assert!(visit_pos < gen_pos);
    assert!(gen_pos < scan_pos);
    assert!(replace_pos < scan_pos);
    assert!(stop_pos < scan_pos);
    assert!(scope_pos < scan_pos);
    assert_eq!(count_saves(&sequence), 1);
}

#[test]
fn open_image_sets_new_generation_before_replacing_images() {
    let (mut s, io, _) = setup();
    s.execute(ViewerCommand::OpenRoot("root".into()));
    s.poll();
    folder(&io, s.generation(), "root", 3);
    s.poll();
    io.borrow_mut().take_calls();

    let prev_gen = s.generation();
    s.execute(ViewerCommand::OpenItem(1));
    let req = s.request("root/1.png".into(), 1024, 1024);
    let missing = vec![req.clone()];
    s.request_images(
        std::slice::from_ref(&req),
        std::slice::from_ref(&req),
        missing,
    );

    let calls = io.borrow_mut().take_calls();
    let new_gen = s.generation();
    assert_ne!(new_gen, prev_gen);
    let gen_pos = calls
        .iter()
        .position(|c| *c == Call::SetGeneration(new_gen))
        .unwrap();
    let empty_replace_pos = calls
        .iter()
        .position(|c| {
            *c == Call::ReplaceImages {
                display: 0,
                prefetch: 0,
            }
        })
        .unwrap();
    let display_replace_pos = calls
        .iter()
        .position(|c| {
            *c == Call::ReplaceImages {
                display: 1,
                prefetch: 0,
            }
        })
        .unwrap();
    assert!(gen_pos < empty_replace_pos);
    assert!(empty_replace_pos < display_replace_pos);
    assert_eq!(count_saves(&calls), 1);
}

#[test]
fn open_media_stops_previous_media_before_opening_and_does_not_play() {
    let (mut s, io, _) = setup();
    s.execute(ViewerCommand::OpenRoot("root".into()));
    s.poll();
    folder(&io, s.generation(), "root", 1);
    if let BackgroundEvent::Folder { contents, .. } = &mut io.borrow_mut().events[0] {
        contents.media.push("root/clip.mp4".into());
    }
    s.poll();
    io.borrow_mut().take_calls();

    s.execute(ViewerCommand::OpenItem(0));
    s.poll();
    let calls = io.borrow_mut().take_calls();
    let stop_pos = calls.iter().position(|c| *c == Call::StopMedia).unwrap();
    let open_pos = calls
        .iter()
        .position(|c| *c == Call::OpenMedia(s.generation(), "root/clip.mp4".into()))
        .unwrap();
    assert!(stop_pos < open_pos);
    assert!(!calls.contains(&Call::PlayMedia));
    assert_eq!(count_saves(&calls), 1);
}

#[test]
fn select_tab_reuses_transferred_folder_contents_without_rescanning() {
    let (mut s, io, _) = setup();
    s.execute(ViewerCommand::OpenRoot("root".into()));
    s.poll();
    folder(&io, s.generation(), "root", 2);
    s.poll();
    s.execute(ViewerCommand::BackgroundItem(0));
    io.borrow_mut().take_calls();

    s.execute(ViewerCommand::SelectTab(1));
    s.poll();
    let to_image = io.borrow_mut().take_calls();
    assert!(!to_image.iter().any(|c| matches!(c, Call::ScanFolder(..))));
    assert_eq!(count_saves(&to_image), 1);

    s.execute(ViewerCommand::SelectTab(0));
    s.poll();
    let to_list = io.borrow_mut().take_calls();
    assert!(!to_list.iter().any(|c| matches!(c, Call::ScanFolder(..))));
    assert_eq!(count_saves(&to_list), 1);
}

#[test]
fn set_display_mode_saves_and_reads_metadata_on_change() {
    let (mut s, io, _) = setup();
    s.execute(ViewerCommand::OpenRoot("root".into()));
    s.poll();
    folder(&io, s.generation(), "root", 4);
    s.poll();
    s.execute(ViewerCommand::OpenItem(0));
    s.poll();
    io.borrow_mut().take_calls();

    // Note: currently `SetDisplayMode` with the same mode still calls `save()` once (no equality guard in service.rs),
    // and does not request metadata in `Single` mode. In ARCH stage 4, unchanged settings should check dirty or coalesce.
    s.execute(ViewerCommand::SetDisplayMode(DisplayMode::Single));
    s.poll();
    let same_calls = io.borrow_mut().take_calls();
    assert!(
        !same_calls
            .iter()
            .any(|c| matches!(c, Call::ReadMetadata(_)))
    );
    assert_eq!(count_saves(&same_calls), 1);

    s.execute(ViewerCommand::SetDisplayMode(DisplayMode::ToLeft));
    s.poll();
    let spread_calls = io.borrow_mut().take_calls();
    assert_eq!(
        spread_calls,
        vec![Call::Save, Call::ReadMetadata(s.generation())]
    );
}

#[test]
fn history_navigation_issues_one_visit_and_one_save() {
    let (mut s, io, _) = setup();
    s.execute(ViewerCommand::OpenRoot("root".into()));
    s.poll();
    s.execute(ViewerCommand::OpenFolder("root/child".into()));
    s.poll();
    io.borrow_mut().take_calls();

    for (case, step) in [
        ("Back", Step::Back),
        ("Forward", Step::Forward),
        ("Up", Step::Up),
    ] {
        s.execute(ViewerCommand::Navigate(step));
        s.poll();
        let calls = io.borrow_mut().take_calls();
        let visits = calls.iter().filter(|c| matches!(c, Call::Visit(_))).count();
        assert_eq!(visits, 1, "{case}: visit count");
        assert_eq!(count_saves(&calls), 1, "{case}: save count");
    }
}

#[test]
fn ensure_tree_and_request_cover_roundtrip_the_active_scope() {
    let (mut s, io, _) = setup();
    s.execute(ViewerCommand::OpenRoot("root".into()));
    s.poll();
    s.execute(ViewerCommand::AddFavorite("root/fav".into()));
    s.execute(ViewerCommand::OpenRoot("active".into()));
    s.poll();
    io.borrow_mut().take_calls();

    s.ensure_tree("root/fav/sub".into());
    let tree_calls = io.borrow_mut().take_calls();
    assert_eq!(
        tree_calls,
        vec![
            Call::SetScope("root/fav".into()),
            Call::ScanTree(s.generation(), "root/fav/sub".into()),
        ]
    );
    io.borrow_mut().events.push(BackgroundEvent::Tree {
        epoch: crate::ids::Epoch::new(s.generation()),
        path: "root/fav/sub".into(),
        folders: vec![],
    });
    s.poll();
    io.borrow_mut().take_calls();

    s.request_cover("root/fav".into());
    let cover_calls = io.borrow_mut().take_calls();
    assert_eq!(
        cover_calls,
        vec![
            Call::SetScope("root/fav".into()),
            Call::ScanCover(s.generation(), "root/fav".into()),
        ]
    );
}

#[test]
fn setting_changes_save_once_and_no_op_values_save_zero_times() {
    let (mut s, io, _) = setup();
    s.execute(ViewerCommand::OpenRoot("root".into()));
    s.poll();
    folder(&io, s.generation(), "root", 1);
    if let BackgroundEvent::Folder { contents, .. } = &mut io.borrow_mut().events[0] {
        contents.media.push("root/clip.mp4".into());
    }
    s.poll();

    io.borrow_mut().take_calls();
    s.execute(ViewerCommand::SetThumbnailEdge(224));
    assert_eq!(io.borrow_mut().take_calls(), Vec::<Call>::new());

    s.execute(ViewerCommand::SetThumbnailEdge(160));
    assert_eq!(io.borrow_mut().take_calls(), vec![Call::Save]);

    s.execute(ViewerCommand::ToggleBranch {
        group: NavGroup::Opened,
        path: "unknown".into(),
    });
    assert_eq!(io.borrow_mut().take_calls(), Vec::<Call>::new());

    s.execute(ViewerCommand::ToggleBranch {
        group: NavGroup::Opened,
        path: "root".into(),
    });
    assert_eq!(io.borrow_mut().take_calls(), vec![Call::Save]);

    s.execute(ViewerCommand::OpenItem(0));
    s.poll();
    io.borrow_mut().take_calls();

    s.execute(ViewerCommand::SetVolume(1.0));
    assert_eq!(io.borrow_mut().take_calls(), Vec::<Call>::new());

    s.execute(ViewerCommand::SetVolume(0.5));
    assert_eq!(
        io.borrow_mut().take_calls(),
        vec![Call::Save, Call::SetVolume(0.5)]
    );
    s.execute(ViewerCommand::SetVolume(0.5));
    assert_eq!(io.borrow_mut().take_calls(), Vec::<Call>::new());
}

#[test]
fn pick_folder_issues_one_pick_and_saves_once_after_selection() {
    let (mut s, io, _) = setup();
    io.borrow_mut().take_calls();

    s.execute(ViewerCommand::PickFolder);
    s.execute(ViewerCommand::PickFolder);
    assert_eq!(io.borrow_mut().take_calls(), vec![Call::PickFolder]);

    io.borrow_mut()
        .events
        .push(BackgroundEvent::Picked(Some(PathBuf::from("chosen"))));
    // The first `poll()` receives `Picked(Some)` and dispatches `OpenRoot`, queuing `Visited`;
    // the second `poll()` adopts `Visited` and saves once.
    s.poll();
    assert_eq!(io.borrow_mut().take_calls(), vec![Call::Visit(1)]);
    s.poll();
    let after_pick = io.borrow_mut().take_calls();
    assert_eq!(
        after_pick
            .iter()
            .filter(|c| **c == Call::PickFolder)
            .count(),
        0
    );
    assert_eq!(count_saves(&after_pick), 1);
}
