use super::super::super::harness::{folder, setup};
use crate::viewing::ViewerCommand;
use favum_domain::navigation::Step;
use std::path::PathBuf;

#[test]
fn media_back_and_forward_step_between_neighbor_media() {
    use ViewerCommand::*;
    let (mut s, io, _) = setup();
    s.execute(OpenRoot("r".into()));
    s.poll();
    folder(&io, s.generation(), "r", 0);
    if let crate::ports::BackgroundEvent::Folder { contents, .. } = &mut io.borrow_mut().events[0] {
        contents.media.push("r/a.mp4".into());
        contents.media.push("r/b.mp4".into());
        contents.media.push("r/c.mp4".into());
    }
    s.poll();
    s.execute(OpenItem(0));
    s.poll();
    assert_eq!(s.media_path(), Some(&PathBuf::from("r/a.mp4")));
    assert!(!s.can_navigate(Step::Back));
    assert!(s.can_navigate(Step::Forward));

    s.execute(Navigate(Step::Forward));
    s.poll();
    assert_eq!(s.media_path(), Some(&PathBuf::from("r/b.mp4")));
    assert!(s.can_navigate(Step::Back));
    assert!(s.can_navigate(Step::Forward));

    s.execute(Navigate(Step::Forward));
    s.poll();
    assert_eq!(s.media_path(), Some(&PathBuf::from("r/c.mp4")));
    assert!(s.can_navigate(Step::Back));
    assert!(!s.can_navigate(Step::Forward));

    s.execute(Navigate(Step::Back));
    s.poll();
    assert_eq!(s.media_path(), Some(&PathBuf::from("r/b.mp4")));
    assert!(s.state().viewing);
}

#[test]
fn new_home_tab_appends_and_selects_without_replacing_existing_tabs() {
    use crate::viewing::TabKind;
    use ViewerCommand::*;
    let (mut s, _, _) = setup();
    s.execute(OpenRoot("root".into()));
    s.poll();
    assert_eq!(s.tab_count(), 1);
    assert_eq!(s.tab_kind(0), TabKind::Folder);

    s.execute(NewHomeTab);
    assert_eq!(s.tab_count(), 2);
    assert_eq!(s.active_index(), 1);
    assert_eq!(s.tab_kind(0), TabKind::Folder);
    assert_eq!(s.tab_folder(0), Some(&PathBuf::from("root")));
    assert_eq!(s.tab_kind(1), TabKind::Home);
    assert!(s.is_home());

    s.execute(NewHomeTab);
    assert_eq!(s.tab_count(), 3);
    assert_eq!(s.active_index(), 2);
    assert_eq!(s.tab_kind(0), TabKind::Folder);
    assert_eq!(s.tab_kind(1), TabKind::Home);
    assert_eq!(s.tab_kind(2), TabKind::Home);
}

#[test]
fn closing_the_last_non_home_tab_turns_it_into_home() {
    use crate::viewing::TabKind;
    use ViewerCommand::*;
    let (mut s, _, _) = setup();
    s.execute(OpenRoot("root".into()));
    s.poll();
    s.execute(CloseTab(0));
    assert_eq!(s.tab_count(), 1);
    assert_eq!(s.active_index(), 0);
    assert_eq!(s.tab_kind(0), TabKind::Home);
    assert!(s.folder().is_none());
}

#[test]
fn last_home_tab_cannot_be_closed() {
    use crate::viewing::TabKind;
    use ViewerCommand::*;
    let (mut s, _, _) = setup();
    assert_eq!(s.tab_count(), 1);
    assert_eq!(s.tab_kind(0), TabKind::Home);
    s.execute(CloseTab(0));
    assert_eq!(s.tab_count(), 1);
    assert_eq!(s.tab_kind(0), TabKind::Home);

    s.execute(NewHomeTab);
    assert_eq!(s.tab_count(), 2);
    s.execute(CloseTab(1));
    assert_eq!(s.tab_count(), 1);
    assert_eq!(s.tab_kind(0), TabKind::Home);
    s.execute(CloseTab(0));
    assert_eq!(s.tab_count(), 1);
    assert_eq!(s.tab_kind(0), TabKind::Home);
}

#[test]
fn folder_open_shows_placeholder_before_visit_completes() {
    use crate::viewing::TabKind;
    use ViewerCommand::*;
    let (mut s, io, saved) = setup();
    s.execute(OpenRoot("r".into()));
    s.poll();
    folder(&io, s.generation(), "r", 2);
    s.poll();
    assert_eq!(s.tab_count(), 1);

    s.execute(BackgroundFolder("r/sub".into()));
    assert_eq!(s.tab_count(), 2);
    assert_eq!(s.active_index(), 0);
    assert!(s.tab_pending(1));
    assert_eq!(s.tab_kind(1), TabKind::Folder);
    assert_eq!(s.tab_label(1), "sub");
    assert_eq!(s.tab_folder(1), Some(&PathBuf::from("r/sub")));
    assert_eq!(saved.borrow().settings.tabs.as_ref().unwrap().len(), 1);
    assert_eq!(saved.borrow().settings.active, 0);

    s.poll();
    assert_eq!(s.tab_count(), 2);
    assert!(!s.tab_pending(1));
    assert_eq!(s.tab_folder(1), Some(&PathBuf::from("r/sub")));
    s.execute(SelectTab(1));
    assert_eq!(s.folder().cloned(), Some("r/sub".into()));
}

#[test]
fn recent_folder_selects_placeholder_immediately() {
    use ViewerCommand::*;
    let (mut s, _, saved) = setup();
    s.execute(OpenRoot("root".into()));
    s.poll();
    s.execute(OpenRecent("loose".into()));
    assert_eq!(s.tab_count(), 2);
    assert_eq!(s.active_index(), 1);
    assert!(s.tab_pending(1));
    assert_eq!(s.tab_label(1), "loose");
    assert_eq!(s.folder().cloned(), Some("loose".into()));
    assert!(s.current_contents().is_none());
    assert_eq!(saved.borrow().settings.tabs.as_ref().unwrap().len(), 1);
    assert_eq!(saved.borrow().settings.active, 0);
    s.poll();
    assert!(!s.tab_pending(1));
    assert_eq!(s.folder().cloned(), Some("loose".into()));
    assert_eq!(s.root().cloned(), Some("loose".into()));
}

#[test]
fn failed_or_closed_placeholder_does_not_leave_a_tab() {
    use crate::ports::BackgroundEvent;
    use ViewerCommand::*;
    let (mut s, io, _) = setup();
    s.execute(OpenRoot("r".into()));
    s.poll();
    s.execute(BackgroundFolder("r/missing".into()));
    assert_eq!(s.tab_count(), 2);
    if let BackgroundEvent::TabOpened { result, .. } = io.borrow_mut().events.last_mut().unwrap() {
        *result = Err(crate::error::ViewerError::FolderUnavailable);
    }
    s.poll();
    assert_eq!(s.tab_count(), 1);
    assert_eq!(
        s.error().as_deref(),
        Some("folder unavailable"),
        "background visit error"
    );

    s.execute(BackgroundFolder("r/later".into()));
    assert_eq!(s.tab_count(), 2);
    s.execute(CloseTab(1));
    assert_eq!(s.tab_count(), 1);
    s.poll();
    assert_eq!(s.tab_count(), 1);
    assert_eq!(s.tab_folder(0), Some(&PathBuf::from("r")));
}

#[test]
fn plus_and_background_image_still_open_immediately() {
    use crate::viewing::TabKind;
    use ViewerCommand::*;
    let (mut s, io, _) = setup();
    s.execute(OpenRoot("r".into()));
    s.poll();
    folder(&io, s.generation(), "r", 3);
    s.poll();
    s.execute(BackgroundItem(1));
    assert_eq!(s.tab_count(), 2);
    assert_eq!(s.active_index(), 0);
    assert_eq!(s.tab_kind(1), TabKind::Image);
    assert!(!s.tab_pending(1));
    s.execute(NewHomeTab);
    assert_eq!(s.tab_count(), 3);
    assert_eq!(s.active_index(), 2);
    assert_eq!(s.tab_kind(2), TabKind::Home);
}

#[test]
fn restore_tab_reopens_closed_tabs_in_lifo_order_and_keeps_state() {
    use ViewerCommand::*;
    let (mut s, io, _) = setup();
    s.execute(OpenRoot("r".into()));
    s.poll();
    folder(&io, s.generation(), "r", 4);
    s.poll();
    s.execute(BackgroundFolder("r/a".into()));
    s.execute(BackgroundItem(2));
    s.poll();
    // Tab order: [r, r/a, 2.png]
    assert_eq!(s.tab_count(), 3);
    assert_eq!(s.tab_folder(1), Some(&PathBuf::from("r/a")));
    assert_eq!(s.tab_progress(2), Some((3, 4)));

    // Close background tab "r/a" (index 1) and active image tab (index 1 after shift).
    s.execute(CloseTab(1));
    s.execute(SelectTab(1));
    s.execute(Next);
    assert_eq!(s.tab_progress(1), Some((4, 4)));
    s.execute(CloseTab(1));
    assert_eq!(s.tab_count(), 1);
    assert_eq!(s.tab_folder(0), Some(&PathBuf::from("r")));

    // First restore brings back the image tab at index 1 with its updated position.
    s.execute(RestoreTab);
    assert_eq!(s.tab_count(), 2);
    assert_eq!(s.active_index(), 1);
    assert_eq!(s.tab_kind(1), crate::viewing::TabKind::Image);
    assert_eq!(s.tab_progress(1), Some((4, 4)));

    // Second restore brings back "r/a" at its original index 1.
    s.execute(RestoreTab);
    assert_eq!(s.tab_count(), 3);
    assert_eq!(s.active_index(), 1);
    assert_eq!(s.tab_folder(1), Some(&PathBuf::from("r/a")));
    assert_eq!(s.tab_kind(2), crate::viewing::TabKind::Image);

    // Extra restore is a no-op when history is empty.
    s.execute(RestoreTab);
    assert_eq!(s.tab_count(), 3);
    assert_eq!(s.active_index(), 1);
}

#[test]
fn restore_tab_skips_placeholders_and_replaces_last_reset_home() {
    use ViewerCommand::*;
    let (mut s, _io, _) = setup();
    s.execute(OpenRoot("r".into()));
    s.poll();

    // Closing a pending placeholder must not push onto closed history.
    s.execute(BackgroundFolder("r/pending".into()));
    assert_eq!(s.tab_count(), 2);
    assert!(s.tab_pending(1));
    s.execute(CloseTab(1));
    assert_eq!(s.tab_count(), 1);
    s.execute(RestoreTab);
    assert_eq!(s.tab_count(), 1);
    assert_eq!(s.tab_folder(0), Some(&PathBuf::from("r")));

    // Closing the last non-home tab resets to Home; restoring replaces that single Home tab.
    s.execute(CloseTab(0));
    assert_eq!(s.tab_count(), 1);
    assert_eq!(s.tab_kind(0), crate::viewing::TabKind::Home);
    s.execute(RestoreTab);
    assert_eq!(s.tab_count(), 1);
    assert_eq!(s.tab_kind(0), crate::viewing::TabKind::Folder);
    assert_eq!(s.tab_folder(0), Some(&PathBuf::from("r")));
}
