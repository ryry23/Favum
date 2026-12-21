use super::super::harness::{folder, setup};
use crate::viewing::ViewerCommand;
use pixhive_domain::navigation::Step;
use std::path::PathBuf;
#[test]
fn preview_tracks_only_latest_hover_and_uses_background_root() {
    use crate::{loading::DecodedImage, ports::BackgroundEvent, viewing::TabKind};
    use ViewerCommand::*;
    let (mut s, io, _) = setup();
    s.execute(OpenRoot("r".into()));
    s.poll();
    folder(&io, s.generation(), "r", 2);
    s.poll();
    assert_eq!(s.tab_kind(0), TabKind::Folder);
    assert_eq!(s.update_tab_preview(Some(0), 256), None);
    s.execute(BackgroundItem(0));
    s.execute(BackgroundItem(1));
    assert_eq!(s.tab_kind(1), TabKind::Image);
    assert_eq!(s.tab_label(1), "1.png");
    s.execute(OpenRoot("elsewhere".into()));
    s.poll();
    let a = s.update_tab_preview(Some(1), 256).unwrap();
    assert_eq!(s.update_tab_preview(Some(1), 256), Some(a));
    assert_eq!(io.borrow().previews.len(), 1);
    assert_eq!(
        io.borrow().previews[0].as_ref().unwrap().target.root,
        PathBuf::from("r")
    );
    assert_ne!(s.root(), Some(&PathBuf::from("r")));
    let b = s.update_tab_preview(Some(2), 1024).unwrap();
    assert_eq!(io.borrow().previews[1].as_ref().unwrap().edge, 512);
    let result = |id, byte| BackgroundEvent::TabPreview {
        id: crate::ids::PreviewId::new(id),
        result: Ok(DecodedImage::rgba([1, 1], vec![byte; 4])),
    };
    io.borrow_mut().events.extend([result(b, 2), result(a, 1)]);
    s.poll();
    assert_eq!(s.take_tab_preview().unwrap().rgba, vec![2; 4]);
    s.update_tab_preview(None, 256);
    io.borrow_mut().events.push(result(b, 3));
    s.poll();
    assert!(s.take_tab_preview().is_none());
}
#[test]
fn tab_history_tracks_the_open_image_and_truncates_on_branch() {
    use ViewerCommand::*;
    let (mut s, io, _) = setup();
    s.execute(OpenRoot("root".into()));
    s.poll();
    s.execute(OpenFolder("root/b".into()));
    s.poll();
    folder(&io, s.generation(), "root/b", 5);
    s.poll();
    s.remember_offset(150.);
    s.execute(OpenItem(1));
    s.execute(Next);
    s.execute(Next);
    assert_eq!(s.tab_count(), 1);
    assert!(s.state().viewing);
    assert!(s.can_navigate(Step::Back));
    s.execute(Navigate(Step::Back));
    assert!(!s.state().viewing);
    assert_eq!(s.restore_position().0, 150.);
    assert_eq!(s.folder().cloned(), Some("root/b".into()));
    assert!(s.can_navigate(Step::Forward));
    s.execute(Navigate(Step::Forward));
    assert!(s.state().viewing);
    assert_eq!(s.state().selected, Some(3));
    s.execute(Navigate(Step::Back));
    assert!(!s.state().viewing);
    s.execute(Navigate(Step::Back));
    s.poll();
    assert_eq!(s.folder().cloned(), Some("root".into()));
}
#[test]
fn forward_to_missing_image_skips_history_and_stays_in_list() {
    use ViewerCommand::*;
    let (mut s, io, _) = setup();
    s.execute(OpenRoot("root".into()));
    s.poll();
    folder(&io, s.generation(), "root", 5);
    s.poll();
    s.execute(OpenItem(1));
    s.execute(Next);
    s.execute(Navigate(Step::Back));
    assert!(!s.state().viewing);
    assert!(s.can_navigate(Step::Forward));
    s.execute(RefreshFolder);
    s.poll();
    folder(&io, s.generation(), "root", 1);
    s.poll();
    s.execute(Navigate(Step::Forward));
    assert!(!s.state().viewing);
    assert!(!s.can_navigate(Step::Forward));
    assert_eq!(s.folder().cloned(), Some("root".into()));
}
#[test]
fn background_sessions_and_empty_sidebar() {
    use ViewerCommand::*;
    let (mut s, io, _) = setup();
    s.execute(OpenRoot("r".into()));
    s.poll();
    folder(&io, s.generation(), "r", 4);
    s.poll();
    s.execute(BackgroundItem(2));
    s.execute(BackgroundFolder("r/sub".into()));
    s.poll();
    assert_eq!(s.tab_count(), 3);
    assert_eq!(s.active_index(), 0);
    assert!(!s.state().viewing);
    s.execute(SelectTab(2));
    assert_eq!(s.state().selected, Some(2));
    s.execute(Next);
    s.execute(SelectTab(1));
    assert_eq!(s.folder().cloned(), Some("r/sub".into()));
    s.execute(CloseTab(0));
    s.execute(CloseTab(0));
    assert_eq!(s.state().selected, Some(3));
    assert!(!s.can_navigate(Step::Back));
    s.execute(Navigate(Step::Back));
    s.execute(ShowList);
    assert!(s.state().viewing);
    assert_eq!(s.state().selected, Some(3));
    s.execute(OpenFolder("r".into()));
    s.poll();
    assert_eq!(s.tab_count(), 1);
    assert_eq!(s.active_index(), 0);
    assert!(!s.state().viewing);
    assert_eq!(s.folder().cloned(), Some("r".into()));
    s.execute(CloseTab(0));
    assert_eq!(s.tab_count(), 1);
    assert_eq!(s.tab_kind(0), crate::viewing::TabKind::Home);
    assert!(s.folder().is_none());
    for step in [Step::Back, Step::Forward, Step::Up] {
        assert!(!s.can_navigate(step));
    }
    s.execute(BackgroundFolder("outside".into()));
    s.poll();
    assert_eq!(s.tab_count(), 1);
    s.execute(BackgroundFolder("r/sub".into()));
    s.poll();
    assert_eq!(s.tab_count(), 1);
    s.execute(CloseTab(0));
    assert_eq!(s.tab_count(), 1);
    s.execute(OpenFolder("r".into()));
    s.poll();
    assert_eq!(s.tab_count(), 1);
}
#[test]
fn middle_click_sessions_switch_left_and_keep_order() {
    use ViewerCommand::*;
    let (mut s, io, _) = setup();
    s.execute(OpenRoot("r".into()));
    s.poll();
    folder(&io, s.generation(), "r", 4);
    s.poll();
    s.execute(BackgroundItem(2));
    assert_eq!(s.active_index(), 0);
    s.execute(SelectTab(1));
    assert!(!s.can_navigate(Step::Back));
    s.execute(SelectTab(0));
    assert!(!s.state().viewing);
    for name in ["r/a", "r/b"] {
        s.execute(BackgroundFolder(name.into()));
    }
    io.borrow_mut().events.reverse();
    s.poll();
    for index in [3, 0, 2, 1, 3, 2, 0, 1] {
        s.execute(SelectTab(index));
        assert_eq!(s.active_index(), index);
        for (i, name) in ["r", "r/b", "r/a", "r"].iter().enumerate() {
            assert_eq!(s.tab_folder(i), Some(&PathBuf::from(name)));
        }
        assert_eq!(s.tab_progress(3), Some((3, 4)));
    }
}
#[test]
fn reorder_preserves_active_session_and_history() {
    use ViewerCommand::*;
    let (mut s, io, _) = setup();
    s.execute(OpenRoot("r".into()));
    s.poll();
    folder(&io, s.generation(), "r", 3);
    s.poll();
    for name in ["r/a", "r/b", "r/c"] {
        s.execute(BackgroundFolder(name.into()));
    }
    s.poll();
    s.execute(OpenItem(1));
    let generation = s.generation();
    let mut order = ["r", "r/c", "r/b", "r/a"].to_vec();
    for from in 0..4 {
        for to in 0..4 {
            s.execute(MoveTab(from, to));
            let moved = order.remove(from);
            order.insert(to, moved);
            for (i, name) in order.iter().enumerate() {
                assert_eq!(s.tab_folder(i), Some(&PathBuf::from(name)));
            }
            assert_eq!(order[s.active_index()], "r");
            assert_eq!(s.state().selected, Some(1));
            assert_eq!(s.generation(), generation);
        }
    }
    s.execute(Navigate(Step::Up));
    assert!(!s.state().viewing);
    assert_eq!(s.folder().cloned(), Some(PathBuf::from("r")));
    assert_eq!(s.list_selection(), Some(1));
}
#[test]
fn document_stays_out_of_the_image_list() {
    use crate::ports::BackgroundEvent;
    use ViewerCommand::*;
    use pixhive_domain::image::ImageMetadata;
    let (mut s, io, _) = setup();
    s.execute(OpenRoot("r".into()));
    s.poll();
    folder(&io, s.generation(), "r", 2);
    if let BackgroundEvent::Folder { contents, .. } = &mut io.borrow_mut().events[0] {
        contents.folders.push("r/sub".into());
        contents.documents.push("r/story.epub".into());
        contents.media.push("r/clip.mp4".into());
    }
    s.poll();
    s.execute(OpenItem(1));
    assert!(s.state().viewing);
    assert_eq!(s.tab_label(s.active_index()), "story.epub");
    assert_eq!(
        s.tab_preview_target(s.active_index()).unwrap().frame,
        Some(0)
    );
    assert_eq!(s.document_path(), Some(&PathBuf::from("r/story.epub")));
    assert_eq!(s.view_count(), 0);
    s.poll();
    assert_eq!(io.borrow().outlines.len(), 1);
    io.borrow_mut().events.push(BackgroundEvent::Frames {
        generation: crate::ids::Generation::new(s.generation()),
        path: "r/story.epub".into(),
        result: Ok(vec![
            ImageMetadata {
                width: 4,
                height: 8,
            },
            ImageMetadata {
                width: 8,
                height: 4,
            },
        ]),
    });
    s.poll();
    assert_eq!(s.view_count(), 2);
    s.execute(Next);
    assert_eq!(s.state().selected, Some(1));
    assert_eq!(
        s.tab_preview_target(s.active_index()).unwrap().frame,
        Some(1)
    );
    assert_eq!(s.document_path(), Some(&PathBuf::from("r/story.epub")));
    s.execute(ShowList);
    assert!(!s.state().viewing);
    assert_eq!(s.list_selection(), Some(1));
    s.execute(BackgroundItem(1));
    s.execute(SelectTab(1));
    assert!(!s.can_navigate(Step::Back));
    assert_eq!(s.document_path(), Some(&PathBuf::from("r/story.epub")));
}
#[test]
fn media_opens_in_the_same_tab_and_stays_stopped() {
    use ViewerCommand::*;
    let (mut s, io, saved) = setup();
    s.execute(OpenRoot("r".into()));
    s.poll();
    folder(&io, s.generation(), "r", 2);
    if let crate::ports::BackgroundEvent::Folder { contents, .. } = &mut io.borrow_mut().events[0] {
        contents.media.push("r/clip.mp4".into());
    }
    s.poll();
    s.execute(OpenItem(0));
    assert!(s.state().viewing);
    assert_eq!(s.tab_label(s.active_index()), "clip.mp4");
    assert!(s.tab_preview_target(s.active_index()).is_none());
    assert_eq!(s.media_path(), Some(&PathBuf::from("r/clip.mp4")));
    assert_eq!(s.view_count(), 0);
    s.poll();
    s.poll();
    assert_eq!(io.borrow().media_opens.len(), 1);
    assert!(s.media().playing);
    s.execute(TogglePlayback);
    assert!(!s.media().playing);
    s.execute(SeekMedia(0.5));
    assert_eq!(s.media().position, 5.);
    s.execute(SetVolume(0.4));
    assert_eq!(s.media().volume, 0.4);
    assert_eq!(saved.borrow().settings.volume, 0.4);
    s.execute(ShowList);
    s.poll();
    s.execute(OpenItem(0));
    s.poll();
    s.poll();
    assert_eq!(s.media().volume, 0.4);
    assert!(s.media().playing);
    s.execute(SeekMedia(0.5));
    assert_eq!(s.media().position, 5.);
    s.execute(ShowList);
    s.poll();
    assert!(!s.state().viewing);
    assert_eq!(s.list_selection(), Some(0));
    assert!(io.borrow().media.path.as_os_str().is_empty());
    s.execute(BackgroundItem(0));
    s.execute(SelectTab(1));
    s.poll();
    assert!(!s.can_navigate(pixhive_domain::navigation::Step::Back));
    assert_eq!(s.media_path(), Some(&PathBuf::from("r/clip.mp4")));
    assert!(!s.media().playing);
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "5種類のタブ種別×全操作の表駆動テストを1つの表で見通しよく保っている"
)]
fn tab_kind_operation_table_covers_all_five_kinds() {
    use crate::{ports::BackgroundEvent, viewing::TabKind};
    use ViewerCommand::*;
    use pixhive_domain::{image::ImageMetadata, viewing::DisplayMode};

    #[derive(Clone, Copy)]
    enum Op {
        Next,
        Previous,
        Up,
        Back,
        Seek(usize),
        ShowList,
        OpenItem(usize),
        SelectTab(usize),
        CloseTab(usize),
        SetDisplayMode(DisplayMode),
    }

    #[derive(Clone, Copy, Debug, PartialEq)]
    struct Expected {
        kind: TabKind,
        viewing: bool,
        selected: Option<usize>,
        list_selection: Option<usize>,
        tab_count: usize,
        can_back: bool,
        can_up: bool,
    }

    // Builds a service whose active tab is in the requested `TabKind`,
    // plus one background tab at index 0 ("root") so `SelectTab(0)` / `CloseTab` work uniformly.
    // Active tab is always at index 1 (`tab_count == 2`) before `op` runs:
    // - Folder: active tab at `root/sub` (entered from `root`), with 1 folder, 1 epub, 1 mp4, 3 images (6 items total), selection = Some(1)
    // - FavoritesList: active tab is FavoritesList (2 favorites: `fav/a`, `fav/b`), selection = Some(0)
    // - Image: active tab opened from `root/sub` via `OpenItem(4)` (image index 1 of 3); note `tab_count == 3`, so we close tab 1 to keep `tab_count == 2` and active == 1!
    // - Document: active tab opened `root/sub/book.epub` in-place via `OpenItem(1)` with 3 frames loaded, at frame 1
    // - Media: active tab opened `root/sub/clip.mp4` in-place via `OpenItem(2)`
    let build = |kind: TabKind| {
        let (mut s, io, _) = setup();
        s.execute(OpenRoot("root".into()));
        s.poll();
        s.execute(AddFavorite("root/fav_a".into()));
        s.execute(AddFavorite("root/fav_b".into()));
        s.execute(BackgroundFolder("root".into()));
        s.poll();
        // Tab 0 is "root" (active), Tab 1 is "root" (background). Select Tab 1 and enter "root/sub".
        s.execute(SelectTab(1));
        s.execute(OpenFolder("root/sub".into()));
        s.poll();
        folder(&io, s.generation(), "root/sub", 3);
        if let BackgroundEvent::Folder { contents, .. } = &mut io.borrow_mut().events[0] {
            contents.folders.push("root/sub/child".into());
            contents.documents.push("root/sub/book.epub".into());
            contents.media.push("root/sub/clip.mp4".into());
        }
        s.poll();
        // Item indices in `root/sub`: 0 = child folder, 1 = book.epub, 2 = clip.mp4, 3 = 0.png, 4 = 1.png, 5 = 2.png.
        match kind {
            TabKind::Home => {
                s.execute(NewHomeTab);
            }
            TabKind::Folder => {
                s.execute(Next); // None (default 0) + 1 => selection = Some(1)
            }
            TabKind::FavoritesList => {
                s.execute(OpenFavoritesIndex);
                s.execute(Previous); // None (default 0) - 1 => selection = Some(0)
            }
            TabKind::OpenedList => {
                s.execute(OpenOpenedIndex);
                s.execute(Previous);
            }
            TabKind::Image => {
                s.execute(OpenItem(4)); // opens image in the current tab (index 1)
            }
            TabKind::Document => {
                s.execute(OpenItem(1));
                s.poll();
                io.borrow_mut().events.push(BackgroundEvent::Frames {
                    generation: crate::ids::Generation::new(s.generation()),
                    path: "root/sub/book.epub".into(),
                    result: Ok(vec![
                        ImageMetadata {
                            width: 400,
                            height: 600,
                        };
                        3
                    ]),
                });
                s.poll();
                s.execute(Next); // selected = Some(1) of 3 frames
            }
            TabKind::Media => {
                s.execute(OpenItem(2));
                s.poll();
            }
        }
        assert_eq!(s.tab_count(), 2);
        assert_eq!(s.active_index(), 1);
        assert_eq!(s.tab_kind(s.active_index()), kind);
        (s, io)
    };

    let cases: &[(&str, TabKind, Op, Expected)] = &[
        // --- TabKind::Folder ---
        (
            "Folder: Next moves list selection forward",
            TabKind::Folder,
            Op::Next,
            Expected {
                kind: TabKind::Folder,
                viewing: false,
                selected: None,
                list_selection: Some(2),
                tab_count: 2,
                can_back: true,
                can_up: true,
            },
        ),
        (
            "Folder: Previous moves list selection backward",
            TabKind::Folder,
            Op::Previous,
            Expected {
                kind: TabKind::Folder,
                viewing: false,
                selected: None,
                list_selection: Some(0),
                tab_count: 2,
                can_back: true,
                can_up: true,
            },
        ),
        (
            "Folder: Up navigates to parent folder",
            TabKind::Folder,
            Op::Up,
            Expected {
                kind: TabKind::Folder,
                viewing: false,
                selected: None,
                list_selection: None,
                tab_count: 2,
                can_back: true,
                can_up: false,
            },
        ),
        (
            "Folder: Back navigates to previous folder",
            TabKind::Folder,
            Op::Back,
            Expected {
                kind: TabKind::Folder,
                viewing: false,
                selected: None,
                list_selection: None,
                tab_count: 2,
                can_back: false,
                can_up: false,
            },
        ),
        (
            "Folder: Seek is ignored while on list",
            TabKind::Folder,
            Op::Seek(2),
            Expected {
                kind: TabKind::Folder,
                viewing: false,
                selected: None,
                list_selection: Some(1),
                tab_count: 2,
                can_back: true,
                can_up: true,
            },
        ),
        (
            "Folder: ShowList is a no-op on list",
            TabKind::Folder,
            Op::ShowList,
            Expected {
                kind: TabKind::Folder,
                viewing: false,
                selected: None,
                list_selection: Some(1),
                tab_count: 2,
                can_back: true,
                can_up: true,
            },
        ),
        (
            "Folder: OpenItem(image) opens a new foreground Image tab without Back history",
            TabKind::Folder,
            Op::OpenItem(3),
            Expected {
                kind: TabKind::Image,
                viewing: true,
                selected: Some(0),
                list_selection: Some(3),
                tab_count: 2,
                can_back: true,
                can_up: true,
            },
        ),
        (
            "Folder: OpenItem(document) opens Document in the same tab with Back history",
            TabKind::Folder,
            Op::OpenItem(1),
            Expected {
                kind: TabKind::Document,
                viewing: true,
                selected: Some(0),
                list_selection: Some(1),
                tab_count: 2,
                can_back: true,
                can_up: true,
            },
        ),
        (
            "Folder: OpenItem(media) opens Media in the same tab with Back history",
            TabKind::Folder,
            Op::OpenItem(2),
            Expected {
                kind: TabKind::Media,
                viewing: true,
                selected: Some(0),
                list_selection: Some(2),
                tab_count: 2,
                can_back: true,
                can_up: true,
            },
        ),
        (
            "Folder: SelectTab switches to tab 0",
            TabKind::Folder,
            Op::SelectTab(0),
            Expected {
                kind: TabKind::Folder,
                viewing: false,
                selected: None,
                list_selection: None,
                tab_count: 2,
                can_back: false,
                can_up: false,
            },
        ),
        (
            "Folder: CloseTab(1) closes active tab and activates tab 0",
            TabKind::Folder,
            Op::CloseTab(1),
            Expected {
                kind: TabKind::Folder,
                viewing: false,
                selected: None,
                list_selection: None,
                tab_count: 1,
                can_back: false,
                can_up: false,
            },
        ),
        (
            "Folder: SetDisplayMode updates mode while staying on list",
            TabKind::Folder,
            Op::SetDisplayMode(DisplayMode::ToLeft),
            Expected {
                kind: TabKind::Folder,
                viewing: false,
                selected: None,
                list_selection: Some(1),
                tab_count: 2,
                can_back: true,
                can_up: true,
            },
        ),
        // --- TabKind::FavoritesList ---
        (
            "FavoritesList: Next moves selection within favorites",
            TabKind::FavoritesList,
            Op::Next,
            Expected {
                kind: TabKind::FavoritesList,
                viewing: false,
                selected: None,
                list_selection: Some(1),
                tab_count: 2,
                can_back: true,
                can_up: true,
            },
        ),
        (
            "FavoritesList: Previous clamps at first favorite",
            TabKind::FavoritesList,
            Op::Previous,
            Expected {
                kind: TabKind::FavoritesList,
                viewing: false,
                selected: None,
                list_selection: Some(0),
                tab_count: 2,
                can_back: true,
                can_up: true,
            },
        ),
        (
            "FavoritesList: ShowList is ignored",
            TabKind::FavoritesList,
            Op::ShowList,
            Expected {
                kind: TabKind::FavoritesList,
                viewing: false,
                selected: None,
                list_selection: Some(0),
                tab_count: 2,
                can_back: true,
                can_up: true,
            },
        ),
        (
            "FavoritesList: Seek is ignored",
            TabKind::FavoritesList,
            Op::Seek(1),
            Expected {
                kind: TabKind::FavoritesList,
                viewing: false,
                selected: None,
                list_selection: Some(0),
                tab_count: 2,
                can_back: true,
                can_up: true,
            },
        ),
        (
            "FavoritesList: OpenItem(0) selects existing nearest list tab and navigates within it",
            TabKind::FavoritesList,
            Op::OpenItem(0),
            Expected {
                kind: TabKind::Folder,
                viewing: false,
                selected: None,
                list_selection: None,
                tab_count: 2,
                can_back: false,
                can_up: false,
            },
        ),
        (
            "FavoritesList: Back returns to previous folder",
            TabKind::FavoritesList,
            Op::Back,
            Expected {
                kind: TabKind::Folder,
                viewing: false,
                selected: None,
                list_selection: None,
                tab_count: 2,
                can_back: false,
                can_up: false,
            },
        ),
        (
            "FavoritesList: Up navigates to parent of tab's underlying history",
            TabKind::FavoritesList,
            Op::Up,
            Expected {
                kind: TabKind::Folder,
                viewing: false,
                selected: None,
                list_selection: None,
                tab_count: 2,
                can_back: true,
                can_up: false,
            },
        ),
        (
            "FavoritesList: SelectTab(0) switches to folder tab",
            TabKind::FavoritesList,
            Op::SelectTab(0),
            Expected {
                kind: TabKind::Folder,
                viewing: false,
                selected: None,
                list_selection: None,
                tab_count: 2,
                can_back: false,
                can_up: false,
            },
        ),
        (
            "FavoritesList: CloseTab(1) closes favorites tab",
            TabKind::FavoritesList,
            Op::CloseTab(1),
            Expected {
                kind: TabKind::Folder,
                viewing: false,
                selected: None,
                list_selection: None,
                tab_count: 1,
                can_back: false,
                can_up: false,
            },
        ),
        // --- TabKind::Image (images only: documents & media excluded from image sequence!) ---
        (
            "Image: Next advances within images only (1 -> 2 of 3)",
            TabKind::Image,
            Op::Next,
            Expected {
                kind: TabKind::Image,
                viewing: true,
                selected: Some(2),
                list_selection: Some(4),
                tab_count: 2,
                can_back: true,
                can_up: true,
            },
        ),
        (
            "Image: Previous steps back within images only (1 -> 0, skipping media & epub)",
            TabKind::Image,
            Op::Previous,
            Expected {
                kind: TabKind::Image,
                viewing: true,
                selected: Some(0),
                list_selection: Some(4),
                tab_count: 2,
                can_back: true,
                can_up: true,
            },
        ),
        (
            "Image: Seek jumps to target image index",
            TabKind::Image,
            Op::Seek(2),
            Expected {
                kind: TabKind::Image,
                viewing: true,
                selected: Some(2),
                list_selection: Some(4),
                tab_count: 2,
                can_back: true,
                can_up: true,
            },
        ),
        (
            "Image: ShowList (Esc) does NOT return to list for an image tab opened from list",
            TabKind::Image,
            Op::ShowList,
            Expected {
                kind: TabKind::Folder,
                viewing: false,
                selected: None,
                list_selection: Some(4),
                tab_count: 2,
                can_back: true,
                can_up: true,
            },
        ),
        (
            "Image: Back is a no-op because image tab has no back history",
            TabKind::Image,
            Op::Back,
            Expected {
                kind: TabKind::Folder,
                viewing: false,
                selected: None,
                list_selection: Some(4),
                tab_count: 2,
                can_back: true,
                can_up: true,
            },
        ),
        (
            "Image: Up transitions image tab to its folder list and selects that image item",
            TabKind::Image,
            Op::Up,
            Expected {
                kind: TabKind::Folder,
                viewing: false,
                selected: None,
                list_selection: Some(4),
                tab_count: 2,
                can_back: true,
                can_up: true,
            },
        ),
        (
            "Image: OpenItem is ignored while viewing",
            TabKind::Image,
            Op::OpenItem(0),
            Expected {
                kind: TabKind::Image,
                viewing: true,
                selected: Some(1),
                list_selection: Some(4),
                tab_count: 2,
                can_back: true,
                can_up: true,
            },
        ),
        (
            "Image: SetDisplayMode keeps viewing image",
            TabKind::Image,
            Op::SetDisplayMode(DisplayMode::ToLeft),
            Expected {
                kind: TabKind::Image,
                viewing: true,
                selected: Some(1),
                list_selection: Some(4),
                tab_count: 2,
                can_back: true,
                can_up: true,
            },
        ),
        (
            "Image: SelectTab(0) switches to folder tab leaving image tab intact",
            TabKind::Image,
            Op::SelectTab(0),
            Expected {
                kind: TabKind::Folder,
                viewing: false,
                selected: None,
                list_selection: None,
                tab_count: 2,
                can_back: false,
                can_up: false,
            },
        ),
        (
            "Image: CloseTab(1) closes image tab",
            TabKind::Image,
            Op::CloseTab(1),
            Expected {
                kind: TabKind::Folder,
                viewing: false,
                selected: None,
                list_selection: None,
                tab_count: 1,
                can_back: false,
                can_up: false,
            },
        ),
        // --- TabKind::Document ---
        (
            "Document: Next advances document frame",
            TabKind::Document,
            Op::Next,
            Expected {
                kind: TabKind::Document,
                viewing: true,
                selected: Some(2),
                list_selection: Some(1),
                tab_count: 2,
                can_back: true,
                can_up: true,
            },
        ),
        (
            "Document: Previous steps back document frame",
            TabKind::Document,
            Op::Previous,
            Expected {
                kind: TabKind::Document,
                viewing: true,
                selected: Some(0),
                list_selection: Some(1),
                tab_count: 2,
                can_back: true,
                can_up: true,
            },
        ),
        (
            "Document: Seek jumps to document frame",
            TabKind::Document,
            Op::Seek(0),
            Expected {
                kind: TabKind::Document,
                viewing: true,
                selected: Some(0),
                list_selection: Some(1),
                tab_count: 2,
                can_back: true,
                can_up: true,
            },
        ),
        (
            "Document: ShowList returns to folder list in the same tab with document selected",
            TabKind::Document,
            Op::ShowList,
            Expected {
                kind: TabKind::Folder,
                viewing: false,
                selected: None,
                list_selection: Some(1),
                tab_count: 2,
                can_back: true,
                can_up: true,
            },
        ),
        (
            "Document: Back returns to folder list in the same tab",
            TabKind::Document,
            Op::Back,
            Expected {
                kind: TabKind::Folder,
                viewing: false,
                selected: None,
                list_selection: Some(1),
                tab_count: 2,
                can_back: true,
                can_up: true,
            },
        ),
        (
            "Document: Up navigates to parent folder",
            TabKind::Document,
            Op::Up,
            Expected {
                kind: TabKind::Folder,
                viewing: false,
                selected: None,
                list_selection: None,
                tab_count: 2,
                can_back: true,
                can_up: false,
            },
        ),
        (
            "Document: OpenItem is ignored while viewing document",
            TabKind::Document,
            Op::OpenItem(3),
            Expected {
                kind: TabKind::Document,
                viewing: true,
                selected: Some(1),
                list_selection: Some(1),
                tab_count: 2,
                can_back: true,
                can_up: true,
            },
        ),
        (
            "Document: SetDisplayMode pairs portrait document frames into spread unit",
            TabKind::Document,
            Op::SetDisplayMode(DisplayMode::ToLeft),
            Expected {
                kind: TabKind::Document,
                viewing: true,
                selected: Some(1),
                list_selection: Some(1),
                tab_count: 2,
                can_back: true,
                can_up: true,
            },
        ),
        // --- TabKind::Media ---
        (
            "Media: Next is ignored for media viewing",
            TabKind::Media,
            Op::Next,
            Expected {
                kind: TabKind::Media,
                viewing: true,
                selected: Some(0),
                list_selection: Some(2),
                tab_count: 2,
                can_back: true,
                can_up: true,
            },
        ),
        (
            "Media: Previous is ignored for media viewing",
            TabKind::Media,
            Op::Previous,
            Expected {
                kind: TabKind::Media,
                viewing: true,
                selected: Some(0),
                list_selection: Some(2),
                tab_count: 2,
                can_back: true,
                can_up: true,
            },
        ),
        (
            "Media: Seek(usize) is ignored for media viewing",
            TabKind::Media,
            Op::Seek(2),
            Expected {
                kind: TabKind::Media,
                viewing: true,
                selected: Some(0),
                list_selection: Some(2),
                tab_count: 2,
                can_back: true,
                can_up: true,
            },
        ),
        (
            "Media: ShowList returns to folder list in the same tab with media selected",
            TabKind::Media,
            Op::ShowList,
            Expected {
                kind: TabKind::Folder,
                viewing: false,
                selected: None,
                list_selection: Some(2),
                tab_count: 2,
                can_back: true,
                can_up: true,
            },
        ),
        (
            "Media: Back returns to folder list in the same tab",
            TabKind::Media,
            Op::Back,
            Expected {
                kind: TabKind::Folder,
                viewing: false,
                selected: None,
                list_selection: Some(2),
                tab_count: 2,
                can_back: true,
                can_up: true,
            },
        ),
        (
            "Media: Up navigates to parent folder",
            TabKind::Media,
            Op::Up,
            Expected {
                kind: TabKind::Folder,
                viewing: false,
                selected: None,
                list_selection: None,
                tab_count: 2,
                can_back: true,
                can_up: false,
            },
        ),
        (
            "Media: OpenItem is ignored while viewing media",
            TabKind::Media,
            Op::OpenItem(3),
            Expected {
                kind: TabKind::Media,
                viewing: true,
                selected: Some(0),
                list_selection: Some(2),
                tab_count: 2,
                can_back: true,
                can_up: true,
            },
        ),
        (
            "Media: SetDisplayMode is ignored while viewing media",
            TabKind::Media,
            Op::SetDisplayMode(DisplayMode::ToLeft),
            Expected {
                kind: TabKind::Media,
                viewing: true,
                selected: Some(0),
                list_selection: Some(2),
                tab_count: 2,
                can_back: true,
                can_up: true,
            },
        ),
    ];

    for (case, initial_kind, op, expected) in cases {
        let (mut s, _) = build(*initial_kind);
        match *op {
            Op::Next => s.execute(Next),
            Op::Previous => s.execute(Previous),
            Op::Up => s.execute(Navigate(Step::Up)),
            Op::Back => s.execute(Navigate(Step::Back)),
            Op::Seek(i) => s.execute(Seek(i)),
            Op::ShowList => s.execute(ShowList),
            Op::OpenItem(i) => s.execute(OpenItem(i)),
            Op::SelectTab(i) => s.execute(SelectTab(i)),
            Op::CloseTab(i) => s.execute(CloseTab(i)),
            Op::SetDisplayMode(m) => s.execute(SetDisplayMode(m)),
        }
        s.poll();
        let actual = Expected {
            kind: s.tab_kind(s.active_index()),
            viewing: s.state().viewing,
            selected: s.state().selected,
            list_selection: s.list_selection(),
            tab_count: s.tab_count(),
            can_back: s.can_navigate(Step::Back),
            can_up: s.can_navigate(Step::Up),
        };
        assert_eq!(actual, *expected, "{case}");
    }
}
