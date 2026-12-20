use super::super::{
    ViewerCommand, ViewerService,
    harness::{FakeBackend, FakeStore, folder, setup},
};
use crate::ports::BackgroundEvent;
use crate::viewing::NavGroup;
use pixhive_domain::navigation::Step;
use std::path::PathBuf;

#[test]
fn favorites_filter_outside_paths_and_keep_tabs_when_removed() {
    let (mut s, _, saved) = setup();
    s.execute(ViewerCommand::OpenRoot("root".into()));
    s.poll();
    for path in ["root/a", "other", "root/../outside"] {
        s.execute(ViewerCommand::ToggleFavorite(path.into()));
    }
    assert_eq!(saved.borrow().settings.opened, vec![PathBuf::from("root")]);
    assert_eq!(
        saved.borrow().settings.favorites,
        vec![PathBuf::from("root/a")]
    );

    s.execute(ViewerCommand::OpenFavorite("root/a".into()));
    s.poll();
    assert_eq!(s.tab_count(), 1);
    assert_eq!(s.active_index(), 0);
    assert_eq!(s.folder().cloned(), Some("root/a".into()));
    assert_eq!(s.root().cloned(), Some("root/a".into()));
    assert_eq!(
        s.opened().cloned().collect::<Vec<_>>(),
        vec![PathBuf::from("root")]
    );
    assert_eq!(s.favorites().count(), 1);

    // Clicking the same favorite again reuses the active list tab.
    s.execute(ViewerCommand::OpenFavorite("root/a".into()));
    s.poll();
    assert_eq!(s.tab_count(), 1);
    assert_eq!(s.active_index(), 0);
    assert_eq!(s.folder().cloned(), Some("root/a".into()));

    // BackgroundFavorite opens a second tab without changing active selection.
    s.execute(ViewerCommand::BackgroundFavorite("root/a".into()));
    s.poll();
    assert_eq!(s.tab_count(), 2);
    assert_eq!(s.active_index(), 0);
    assert_eq!(s.folder().cloned(), Some("root/a".into()));

    // Removing a favorite leaves open tabs intact; removing an opened root closes tabs sharing that root.
    s.execute(ViewerCommand::OpenRoot("other".into()));
    s.poll();
    assert_eq!(s.tab_count(), 2);
    assert_eq!(s.folder().cloned(), Some("other".into()));
    assert_eq!(
        s.opened().cloned().collect::<Vec<_>>(),
        vec![PathBuf::from("root"), PathBuf::from("other")]
    );
    s.execute(ViewerCommand::SelectTab(1));
    assert_eq!(s.folder().cloned(), Some("root/a".into()));
    s.execute(ViewerCommand::RemoveFavorite("root/a".into()));
    assert_eq!(s.tab_count(), 2);
    assert_eq!(s.favorites().count(), 0);
    s.execute(ViewerCommand::RemoveOpened("other".into()));
    assert_eq!(s.tab_count(), 1);
    assert_eq!(
        s.opened().cloned().collect::<Vec<_>>(),
        vec![PathBuf::from("root")]
    );
}

#[test]
fn favorites_tree_expansion_is_independent_of_opened_root_changes() {
    let (mut s, _, _) = setup();
    s.execute(ViewerCommand::OpenRoot("root".into()));
    s.poll();
    s.execute(ViewerCommand::AddFavorite("root/a".into()));
    s.execute(ViewerCommand::OpenFavorite("root/a".into()));
    s.poll();
    assert_eq!(s.tree_open(), None);
    s.execute(ViewerCommand::BackgroundFavorite("root/a".into()));
    s.poll();
    s.execute(ViewerCommand::OpenRoot("other".into()));
    s.poll();
    assert_eq!(s.tree_open(), None);
    s.execute(ViewerCommand::ToggleBranch {
        group: crate::settings::NavGroup::Opened,
        path: "other".into(),
    });
    assert_eq!(s.tree_open().map(PathBuf::from), Some("other".into()));
    s.execute(ViewerCommand::CollapseTree(NavGroup::Opened));
    assert!(s.tree_open().is_none());
    assert_eq!(s.folder().cloned(), Some("other".into()));
    s.execute(ViewerCommand::SelectTab(1));
    assert_eq!(s.folder().cloned(), Some("root/a".into()));
    assert!(s.tree_open().is_none());
}

#[test]
fn favorites_and_opened_folders_survive_restart_separately() {
    let (mut s, io, saved) = setup();
    s.execute(ViewerCommand::OpenRoot("root".into()));
    s.poll();
    s.execute(ViewerCommand::AddFavorite("root/a".into()));
    assert_eq!(s.favorites().count(), 1);
    let mut restored = ViewerService::new(Box::new(FakeBackend(io)), Box::new(FakeStore(saved)));
    restored.poll();
    assert_eq!(restored.opened().count(), 1);
    assert_eq!(restored.favorites().count(), 1);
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
fn only_open_root_registers_a_designated_folder() {
    let (mut s, _, _) = setup();
    s.execute(ViewerCommand::OpenRecent("loose".into()));
    s.poll();
    assert_eq!(s.tab_count(), 2);
    assert_eq!(s.active_index(), 1);
    assert_eq!(s.folder().cloned(), Some("loose".into()));
    assert_eq!(s.root().cloned(), Some("loose".into()));
    assert!(s.tree_open().is_none());
    assert_eq!(s.opened().count(), 0);

    s.execute(ViewerCommand::OpenRoot("root".into()));
    s.poll();
    assert_eq!(
        s.opened().cloned().collect::<Vec<_>>(),
        vec![PathBuf::from("root")]
    );
    assert_eq!(s.tab_count(), 2);
    assert_eq!(s.folder().cloned(), Some("root".into()));
    assert!(s.tree_open().is_none());

    s.execute(ViewerCommand::OpenOpened("root".into()));
    s.poll();
    s.execute(ViewerCommand::OpenRecent("root/recent".into()));
    s.poll();
    s.execute(ViewerCommand::OpenFavorite("root/fav".into()));
    s.poll();
    s.execute(ViewerCommand::BackgroundFavorite("other".into()));
    s.poll();
    assert_eq!(
        s.opened().cloned().collect::<Vec<_>>(),
        vec![PathBuf::from("root")]
    );
}

#[test]
fn recent_and_favorite_opens_assign_tab_origins_and_reveal_tree_on_tab_switch() {
    let (mut s, _, _) = setup();
    s.execute(ViewerCommand::OpenRoot("root".into()));
    s.poll();

    // OpenRecent creates a new foreground tab beside active with its own root and does not expand tree.
    s.execute(ViewerCommand::OpenRecent("root/recent".into()));
    s.poll();
    assert_eq!(s.tab_count(), 2);
    assert_eq!(s.active_index(), 1);
    assert_eq!(s.folder().cloned(), Some("root/recent".into()));
    assert_eq!(s.root().cloned(), Some("root/recent".into()));
    assert!(s.tree_open().is_none());

    // OpenOpened jumps back to the matching list tab (tab 0) without revealing tree;
    // OpenRecent("root") adds another own-root tab at index 1; explicit SelectTab(0) reveals "root" in tree.
    s.execute(ViewerCommand::OpenOpened("root".into()));
    s.poll();
    assert_eq!(s.tab_count(), 2);
    assert_eq!(s.active_index(), 1);
    assert_eq!(s.folder().cloned(), Some("root".into()));
    assert!(s.tree_open().is_none());
    s.execute(ViewerCommand::OpenRecent("root".into()));
    s.poll();
    assert_eq!(s.tab_count(), 3);
    assert_eq!(s.active_index(), 2);
    assert!(s.tree_open().is_none());
    s.execute(ViewerCommand::SelectTab(0));
    assert_eq!(s.tree_open().map(PathBuf::from), Some("root".into()));
    s.execute(ViewerCommand::SelectTab(1));

    // OpenFavorite("root/fav") reuses active tab 1 (whose root is "root") and reveals "root";
    // BackgroundFavorite("other") inserts a background tab at index 2 with its own root "other".
    s.execute(ViewerCommand::OpenFavorite("root/fav".into()));
    s.poll();
    assert_eq!(s.root().cloned(), Some("root/fav".into()));
    assert_eq!(s.folder().cloned(), Some("root/fav".into()));
    assert_eq!(s.tree_open().map(PathBuf::from), Some("root".into()));
    assert_eq!(s.tab_count(), 3);
    assert_eq!(s.active_index(), 1);
    s.execute(ViewerCommand::BackgroundFavorite("other".into()));
    s.poll();
    assert_eq!(s.tab_count(), 4);
    assert_eq!(s.active_index(), 1);
    assert_eq!(s.folder().cloned(), Some("root/fav".into()));
    s.execute(ViewerCommand::SelectTab(2));
    assert_eq!(s.folder().cloned(), Some("other".into()));
    assert_eq!(s.root().cloned(), Some("other".into()));
}

fn replace_visit_root(
    io: &std::rc::Rc<std::cell::RefCell<super::super::harness::FakeIo>>,
    root: &str,
) {
    let mut io = io.borrow_mut();
    let BackgroundEvent::Visited { result, .. } = io.events.last_mut().expect("visit") else {
        panic!("visit");
    };
    let visit = result.as_mut().expect("opened");
    visit.root = root.into();
    visit.folder = root.into();
}

#[test]
fn visited_root_canonicalization_aligns_designated_folders_for_open_and_nav_click() {
    let canonical = r"\\?\plain";

    // Case 1: OpenRoot adopts canonical visited root and deduplicates repeated OpenRoot.
    {
        let (mut s, io, _) = setup();
        s.execute(ViewerCommand::OpenRoot("plain".into()));
        replace_visit_root(&io, canonical);
        s.poll();
        assert_eq!(
            s.opened().cloned().collect::<Vec<_>>(),
            vec![PathBuf::from(canonical)]
        );
        assert!(s.tree_open().is_none());
        assert_eq!(s.root().cloned(), Some(canonical.into()));
        s.execute(ViewerCommand::OpenRoot("plain".into()));
        replace_visit_root(&io, canonical);
        s.poll();
        assert_eq!(
            s.opened().cloned().collect::<Vec<_>>(),
            vec![PathBuf::from(canonical)]
        );
        assert!(s.tree_open().is_none());
    }

    // Case 2: OpenOpened nav click also aligns the registered entry in place without touching favorites.
    {
        let (mut s, io, _) = setup();
        s.execute(ViewerCommand::OpenRoot("plain".into()));
        s.poll();
        s.execute(ViewerCommand::OpenRoot("other".into()));
        s.poll();
        s.execute(ViewerCommand::OpenOpened("plain".into()));
        replace_visit_root(&io, canonical);
        s.poll();
        assert_eq!(
            s.opened().cloned().collect::<Vec<_>>(),
            vec![PathBuf::from(canonical), PathBuf::from("other")]
        );
        assert!(s.tree_open().is_none());
        assert_eq!(s.root().cloned(), Some(canonical.into()));
        assert_eq!(s.favorites().count(), 0);
    }
}
