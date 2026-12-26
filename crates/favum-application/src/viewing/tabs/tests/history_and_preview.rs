use super::super::super::harness::{folder, setup};
use crate::viewing::ViewerCommand;
use favum_domain::navigation::Step;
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
    assert_eq!(s.tab_kind(2), TabKind::Image);
    assert_eq!(s.tab_label(2), "1.png");
    s.execute(OpenRoot("elsewhere".into()));
    s.poll();
    let a = s.update_tab_preview(Some(2), 256).unwrap();
    assert_eq!(s.update_tab_preview(Some(2), 256), Some(a));
    assert_eq!(io.borrow().previews.len(), 1);
    assert_eq!(
        io.borrow().previews[0].as_ref().unwrap().target.root,
        PathBuf::from("r")
    );
    assert_ne!(s.root(), Some(&PathBuf::from("r")));
    let b = s.update_tab_preview(Some(1), 1024).unwrap();
    assert_eq!(io.borrow().previews[1].as_ref().unwrap().edge, 512);
    let result = |id, byte| BackgroundEvent::TabPreview {
        id,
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
fn background_tabs_and_empty_sidebar() {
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
    s.execute(SelectTab(1));
    assert_eq!(s.state().selected, Some(2));
    s.execute(Next);
    s.execute(SelectTab(2));
    assert_eq!(s.folder().cloned(), Some("r/sub".into()));
    s.execute(CloseTab(0));
    s.execute(CloseTab(1));
    assert_eq!(s.state().selected, Some(3));
    assert!(!s.can_navigate(Step::Back));
    s.execute(Navigate(Step::Back));
    assert!(s.state().viewing);
    assert_eq!(s.state().selected, Some(3));
    s.execute(ShowList);
    assert!(!s.state().viewing);
    assert_eq!(s.folder().cloned(), Some("r".into()));
    assert_eq!(s.list_selection(), Some(3));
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
    assert_eq!(s.tab_count(), 2);
    s.execute(CloseTab(1));
    assert_eq!(s.tab_count(), 1);
    s.execute(OpenFolder("r".into()));
    s.poll();
    assert_eq!(s.tab_count(), 1);
}
#[test]
fn middle_click_tabs_switch_left_and_keep_order() {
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
        for (i, name) in ["r", "r/a", "r/b", "r"].iter().enumerate() {
            assert_eq!(s.tab_folder(i), Some(&PathBuf::from(name)));
        }
        assert_eq!(s.tab_progress(3), Some((3, 4)));
    }
}
#[test]
fn reorder_preserves_active_tab_and_history() {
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
    let mut order = ["r", "r/a", "r/b", "r/c"].to_vec();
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
    use favum_domain::image::ImageMetadata;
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
fn media_opens_in_the_same_tab_and_autoplays() {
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
    assert!(!s.can_navigate(favum_domain::navigation::Step::Back));
    assert_eq!(s.media_path(), Some(&PathBuf::from("r/clip.mp4")));
    assert!(!s.media().playing);
}
