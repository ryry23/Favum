use super::super::{
    ViewerCommand, ViewerService,
    harness::{FakeBackend, FakeStore, folder, setup},
};
use crate::ports::BackgroundEvent;
use pixhive_domain::navigation::Step;
use std::path::PathBuf;

#[test]
fn bookmarks_filter_outside_paths_and_keep_tabs_when_removed() {
    let (mut s, _, saved) = setup();
    s.execute(ViewerCommand::OpenRoot("root".into()));
    s.poll();
    for path in ["root/a", "other", "root/../outside"] {
        s.execute(ViewerCommand::ToggleBookmark(path.into()));
    }
    assert_eq!(saved.borrow().settings.roots, vec![PathBuf::from("root")]);
    assert_eq!(
        saved.borrow().settings.bookmarks,
        vec![PathBuf::from("root/a")]
    );

    // Opening a bookmark inside a library root uses the library root and navigates to the subfolder.
    s.execute(ViewerCommand::OpenBookmark("root/a".into()));
    s.poll();
    assert_eq!(s.tab_count(), 1);
    assert_eq!(s.active_index(), 0);
    assert_eq!(s.folder().cloned(), Some("root/a".into()));
    assert_eq!(s.root().cloned(), Some("root".into()));
    assert_eq!(
        s.roots().cloned().collect::<Vec<_>>(),
        vec![PathBuf::from("root")]
    );
    assert_eq!(s.bookmarks().count(), 1);

    // BackgroundBookmark opens a second tab without changing active selection.
    s.execute(ViewerCommand::BackgroundBookmark("root/a".into()));
    s.poll();
    assert_eq!(s.tab_count(), 2);
    assert_eq!(s.active_index(), 0);
    assert_eq!(s.folder().cloned(), Some("root/a".into()));

    // Removing a bookmark leaves open tabs and library roots intact.
    s.execute(ViewerCommand::RemoveBookmark("root/a".into()));
    assert_eq!(s.tab_count(), 2);
    assert_eq!(s.bookmarks().count(), 0);
    assert_eq!(s.roots().count(), 1);

    // Removing a library root closes tabs sharing that root.
    s.execute(ViewerCommand::OpenRoot("other".into()));
    s.poll();
    assert_eq!(s.tab_count(), 2);
    assert_eq!(s.folder().cloned(), Some("other".into()));
    s.execute(ViewerCommand::RemoveLibrary("other".into()));
    assert_eq!(s.tab_count(), 1);
    assert_eq!(
        s.roots().cloned().collect::<Vec<_>>(),
        vec![PathBuf::from("root")]
    );
}

#[test]
fn bookmark_outside_library_opens_as_temporary_root() {
    let (mut s, _, _) = setup();
    s.execute(ViewerCommand::OpenRoot("root".into()));
    s.poll();
    s.execute(ViewerCommand::AddBookmark("root/sub".into()));
    s.execute(ViewerCommand::RemoveLibrary("root".into()));
    assert_eq!(s.roots().count(), 0);
    assert_eq!(s.bookmarks().count(), 1);

    s.execute(ViewerCommand::OpenBookmark("root/sub".into()));
    s.poll();
    assert_eq!(s.folder().cloned(), Some("root/sub".into()));
    assert_eq!(s.root().cloned(), Some("root/sub".into()));
    assert_eq!(s.roots().count(), 0);
    assert!(s.tree_open().is_none());
}

#[test]
fn bookmark_move_reorders_and_persists() {
    let (mut s, io, saved) = setup();
    s.execute(ViewerCommand::OpenRoot("root".into()));
    s.poll();
    s.execute(ViewerCommand::AddBookmark("root/a".into()));
    s.execute(ViewerCommand::AddBookmark("root/b".into()));
    s.execute(ViewerCommand::AddBookmark("root/c".into()));
    s.execute(ViewerCommand::MoveBookmark(2, 0));
    assert_eq!(
        s.bookmarks().cloned().collect::<Vec<_>>(),
        vec![
            PathBuf::from("root/c"),
            PathBuf::from("root/a"),
            PathBuf::from("root/b")
        ]
    );
    drop(s);
    let mut restored = ViewerService::new(Box::new(FakeBackend(io)), Box::new(FakeStore(saved)));
    restored.poll();
    assert_eq!(
        restored.bookmarks().cloned().collect::<Vec<_>>(),
        vec![
            PathBuf::from("root/c"),
            PathBuf::from("root/a"),
            PathBuf::from("root/b")
        ]
    );
}

#[test]
fn bookmarks_and_roots_survive_restart_separately() {
    let (mut s, io, saved) = setup();
    s.execute(ViewerCommand::OpenRoot("root".into()));
    s.poll();
    s.execute(ViewerCommand::AddBookmark("root/a".into()));
    assert_eq!(s.bookmarks().count(), 1);
    let mut restored = ViewerService::new(Box::new(FakeBackend(io)), Box::new(FakeStore(saved)));
    restored.poll();
    assert_eq!(restored.roots().count(), 1);
    assert_eq!(restored.bookmarks().count(), 1);
}

#[test]
fn recent_folders_keep_ten_opened_paths_and_skip_history() {
    let (mut s, io, saved) = setup();
    s.execute(ViewerCommand::OpenRoot("root".into()));
    s.poll();
    folder(&io, s.generation(), "root", 1);
    s.poll();
    s.execute(ViewerCommand::OpenItem(0));
    assert_eq!(
        s.recent().cloned().collect::<Vec<_>>(),
        vec![PathBuf::from("root")]
    );
    s.execute(ViewerCommand::OpenFolder("root/a".into()));
    s.poll();
    s.execute(ViewerCommand::Navigate(Step::Back));
    s.poll();
    s.execute(ViewerCommand::Navigate(Step::Up));
    s.poll();
    assert_eq!(
        s.recent().cloned().collect::<Vec<_>>(),
        vec![PathBuf::from("root/a"), PathBuf::from("root")]
    );
    s.execute(ViewerCommand::BackgroundFolder("root/a".into()));
    s.poll();
    assert_eq!(s.recent().next().map(PathBuf::from), Some("root/a".into()));
    for n in 0..12 {
        s.execute(ViewerCommand::OpenFolder(format!("root/{n}").into()));
        s.poll();
    }
    let recent: Vec<_> = s.recent().cloned().collect();
    assert_eq!(recent.len(), 10);
    assert_eq!(recent[0], PathBuf::from("root/11"));
    assert!(!recent.iter().any(|path| path == &PathBuf::from("root")));
    s.execute(ViewerCommand::OpenFolder("root/5".into()));
    s.poll();
    assert_eq!(s.recent().next().map(PathBuf::from), Some("root/5".into()));
    assert_eq!(s.recent().count(), 10);
    let kept: Vec<_> = s.recent().cloned().collect();
    let mut restored = ViewerService::new(Box::new(FakeBackend(io)), Box::new(FakeStore(saved)));
    assert_eq!(restored.recent().cloned().collect::<Vec<_>>(), kept);
    restored.poll();
    assert_eq!(restored.recent().cloned().collect::<Vec<_>>(), kept);
}

#[test]
fn only_open_root_registers_a_library_root() {
    let (mut s, _, _) = setup();
    s.execute(ViewerCommand::OpenRecent("loose".into()));
    s.poll();
    assert_eq!(s.tab_count(), 2);
    assert_eq!(s.active_index(), 1);
    assert_eq!(s.folder().cloned(), Some("loose".into()));
    assert_eq!(s.root().cloned(), Some("loose".into()));
    assert!(s.tree_open().is_none());
    assert_eq!(s.roots().count(), 0);

    s.execute(ViewerCommand::OpenRoot("root".into()));
    s.poll();
    assert_eq!(
        s.roots().cloned().collect::<Vec<_>>(),
        vec![PathBuf::from("root")]
    );
    assert_eq!(s.tab_count(), 2);
    assert_eq!(s.folder().cloned(), Some("root".into()));
    assert!(s.tree_open().is_none());

    s.execute(ViewerCommand::OpenLibrary("root".into()));
    s.poll();
    s.execute(ViewerCommand::OpenRecent("root/recent".into()));
    s.poll();
    s.execute(ViewerCommand::OpenBookmark("root/fav".into()));
    s.poll();
    s.execute(ViewerCommand::BackgroundBookmark("other".into()));
    s.poll();
    assert_eq!(
        s.roots().cloned().collect::<Vec<_>>(),
        vec![PathBuf::from("root")]
    );
}

fn replace_visit_root(
    io: &std::rc::Rc<std::cell::RefCell<super::super::harness::FakeIo>>,
    root: &str,
) {
    let mut io = io.borrow_mut();
    let BackgroundEvent::Visited { result, .. } = io.events.last_mut().expect("visit") else {
        panic!("visit");
    };
    let visit = result.as_mut().expect("roots");
    visit.root = root.into();
    visit.folder = root.into();
}

#[test]
fn visited_root_canonicalization_aligns_library_roots_for_open_and_nav_click() {
    let canonical = r"\\?\plain";

    {
        let (mut s, io, _) = setup();
        s.execute(ViewerCommand::OpenRoot("plain".into()));
        replace_visit_root(&io, canonical);
        s.poll();
        assert_eq!(
            s.roots().cloned().collect::<Vec<_>>(),
            vec![PathBuf::from(canonical)]
        );
        assert!(s.tree_open().is_none());
        assert_eq!(s.root().cloned(), Some(canonical.into()));
        s.execute(ViewerCommand::OpenRoot("plain".into()));
        replace_visit_root(&io, canonical);
        s.poll();
        assert_eq!(
            s.roots().cloned().collect::<Vec<_>>(),
            vec![PathBuf::from(canonical)]
        );
        assert!(s.tree_open().is_none());
    }

    {
        let (mut s, io, _) = setup();
        s.execute(ViewerCommand::OpenRoot("plain".into()));
        s.poll();
        s.execute(ViewerCommand::OpenRoot("other".into()));
        s.poll();
        s.execute(ViewerCommand::OpenLibrary("plain".into()));
        replace_visit_root(&io, canonical);
        s.poll();
        assert_eq!(
            s.roots().cloned().collect::<Vec<_>>(),
            vec![PathBuf::from(canonical), PathBuf::from("other")]
        );
        assert!(s.tree_open().is_none());
        assert_eq!(s.root().cloned(), Some(canonical.into()));
        assert_eq!(s.bookmarks().count(), 0);
    }
}
