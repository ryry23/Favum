use super::super::super::harness::setup;
use crate::{ids::Epoch, ports::BackgroundEvent, viewing::ViewerCommand};
use favum_domain::navigation::Step;
use std::path::{Path, PathBuf};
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
