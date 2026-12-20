use super::{
    ViewerCommand, ViewerService,
    harness::{FakeBackend, FakeStore, folder, setup},
};
use crate::ports::BackgroundEvent;
use crate::viewing::NavGroup;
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

fn replace_visit_root(io: &std::rc::Rc<std::cell::RefCell<super::harness::FakeIo>>, root: &str) {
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

#[test]
fn folder_click_reuse_table_on_single_list_tab() {
    // Table of clicks starting from the exact same initial state:
    // 1 active list tab with `root = "root"`, `folder = "root/child"`, `opened = ["root"]`, `favorites = ["root/fav"]`, scroll offset = 40.
    enum Click {
        OpenOpened(&'static str),
        BackgroundOpened(&'static str),
        OpenFavorite(&'static str),
        OpenFolder(&'static str),
    }

    #[derive(Debug, PartialEq)]
    struct TabOutcome {
        tab_count: usize,
        active: usize,
        root: &'static str,
        folder: &'static str,
        preserves_offset: bool,
    }

    let cases: &[(&str, Click, TabOutcome)] = &[
        (
            "OpenOpened on current folder is a no-op and preserves scroll offset",
            Click::OpenOpened("root/child"),
            TabOutcome {
                tab_count: 1,
                active: 0,
                root: "root/child",
                folder: "root/child",
                preserves_offset: false,
            },
        ),
        (
            "OpenOpened on ancestor root reuses the list tab under the same root",
            Click::OpenOpened("root"),
            TabOutcome {
                tab_count: 1,
                active: 0,
                root: "root",
                folder: "root",
                preserves_offset: false,
            },
        ),
        (
            "OpenOpened on sibling outside ancestor/descendant replaces root on the list tab",
            Click::OpenOpened("root/other"),
            TabOutcome {
                tab_count: 1,
                active: 0,
                root: "root/other",
                folder: "root/other",
                preserves_offset: false,
            },
        ),
        (
            "OpenFolder on sibling within current root navigates in the same tab keeping root",
            Click::OpenFolder("root/sibling"),
            TabOutcome {
                tab_count: 1,
                active: 0,
                root: "root",
                folder: "root/sibling",
                preserves_offset: false,
            },
        ),
        (
            "OpenFolder outside current root replaces the list tab with the new root",
            Click::OpenFolder("outside"),
            TabOutcome {
                tab_count: 1,
                active: 0,
                root: "outside",
                folder: "outside",
                preserves_offset: false,
            },
        ),
        (
            "OpenFavorite on unrelated group path replaces the list tab",
            Click::OpenFavorite("fav_other"),
            TabOutcome {
                tab_count: 1,
                active: 0,
                root: "fav_other",
                folder: "fav_other",
                preserves_offset: false,
            },
        ),
        (
            "BackgroundOpened appends a background tab with its own root without switching active",
            Click::BackgroundOpened("root/child"),
            TabOutcome {
                tab_count: 2,
                active: 0,
                root: "root",
                folder: "root/child",
                preserves_offset: true,
            },
        ),
    ];

    for (case, click, expected) in cases {
        let (mut s, io, _) = setup();
        s.execute(ViewerCommand::OpenRoot("root".into()));
        s.poll();
        s.execute(ViewerCommand::AddFavorite("root/fav".into()));
        s.execute(ViewerCommand::OpenFolder("root/child".into()));
        s.poll();
        s.remember_offset(40.);
        io.borrow_mut().events.clear();

        match *click {
            Click::OpenOpened(p) => s.execute(ViewerCommand::OpenOpened(p.into())),
            Click::BackgroundOpened(p) => s.execute(ViewerCommand::BackgroundOpened(p.into())),
            Click::OpenFavorite(p) => s.execute(ViewerCommand::OpenFavorite(p.into())),
            Click::OpenFolder(p) => s.execute(ViewerCommand::OpenFolder(p.into())),
        }
        // OpenOpened("root/child") now navigates/reuses per new tab UX.
        s.poll();

        let actual = TabOutcome {
            tab_count: s.tab_count(),
            active: s.active_index(),
            root: "",
            folder: "",
            preserves_offset: s.restore_position().0 == 40.,
        };
        assert_eq!(actual.tab_count, expected.tab_count, "{case}: tab_count");
        assert_eq!(actual.active, expected.active, "{case}: active");
        assert_eq!(
            s.root().and_then(|p| p.to_str()),
            Some(expected.root),
            "{case}: root"
        );
        assert_eq!(
            s.folder().and_then(|p| p.to_str()),
            Some(expected.folder),
            "{case}: folder"
        );
        assert_eq!(
            actual.preserves_offset, expected.preserves_offset,
            "{case}: offset"
        );
        if matches!(click, Click::BackgroundOpened("root/child")) {
            s.execute(ViewerCommand::SelectTab(1));
            assert_eq!(s.folder().cloned(), Some("root/child".into()));
            assert_eq!(s.root().cloned(), Some("root/child".into()));
        }
    }
}

#[test]
fn image_tab_does_not_take_a_folder_click() {
    let (mut s, io, _) = setup();
    s.execute(ViewerCommand::OpenRoot("root".into()));
    s.poll();
    folder(&io, s.generation(), "root", 1);
    s.poll();
    s.execute(ViewerCommand::OpenItem(0));
    assert_eq!(s.tab_count(), 1);
    assert_eq!(s.active_index(), 0);
    assert!(s.state().viewing);
    s.execute(ViewerCommand::OpenOpened("root".into()));
    assert_eq!(s.tab_count(), 1);
    assert_eq!(s.active_index(), 0);
    assert!(s.state().viewing);
    assert_eq!(s.folder().cloned(), Some("root".into()));
    s.execute(ViewerCommand::OpenFolder("other".into()));
    s.poll();
    assert_eq!(s.tab_count(), 1);
    assert_eq!(s.active_index(), 0);
    assert_eq!(s.folder().cloned(), Some("other".into()));
    s.execute(ViewerCommand::SelectTab(0));
    assert!(!s.state().viewing);
    assert_eq!(s.folder().cloned(), Some("other".into()));
}
#[test]
fn up_from_an_image_opens_its_folder() {
    let (mut s, io, _) = setup();
    s.execute(ViewerCommand::OpenRoot("root".into()));
    s.poll();
    s.execute(ViewerCommand::OpenFolder("root/child".into()));
    s.poll();
    folder(&io, s.generation(), "root/child", 3);
    s.poll();
    s.execute(ViewerCommand::OpenItem(1));
    assert_eq!(s.tab_count(), 1);
    assert!(s.state().viewing);
    assert!(s.can_navigate(Step::Up));
    s.execute(ViewerCommand::Navigate(Step::Up));
    assert_eq!(s.tab_count(), 1);
    assert!(!s.state().viewing);
    assert_eq!(s.folder().cloned(), Some("root/child".into()));
    assert_eq!(s.root().cloned(), Some("root".into()));
    assert_eq!(s.list_selection(), Some(1));
    s.execute(ViewerCommand::Navigate(Step::Up));
    s.poll();
    assert_eq!(s.folder().cloned(), Some("root".into()));
}
#[test]
fn left_click_picks_the_nearest_folder_tab() {
    let (mut s, _, _) = setup();
    s.execute(ViewerCommand::OpenRoot("shared".into()));
    s.poll();
    s.execute(ViewerCommand::BackgroundFavorite("shared".into()));
    s.poll();
    s.execute(ViewerCommand::BackgroundFavorite("other".into()));
    s.poll();
    s.execute(ViewerCommand::SelectTab(1));
    assert_eq!(s.tab_count(), 3);
    assert_eq!(s.active_index(), 1);
    s.execute(ViewerCommand::OpenFavorite("shared".into()));
    assert_eq!(s.tab_count(), 3);
    assert_eq!(s.active_index(), 1);
    assert_eq!(s.folder().cloned(), Some("other".into()));
    for index in (0..3).rev() {
        s.execute(ViewerCommand::CloseTab(index));
    }
    s.execute(ViewerCommand::OpenRoot("shared".into()));
    s.poll();
    s.execute(ViewerCommand::BackgroundFavorite("shared".into()));
    s.poll();
    s.execute(ViewerCommand::SelectTab(1));
    s.execute(ViewerCommand::BackgroundFavorite("other".into()));
    s.poll();
    s.execute(ViewerCommand::SelectTab(2));
    s.execute(ViewerCommand::OpenFavorite("shared".into()));
    assert_eq!(s.tab_count(), 3);
    assert_eq!(s.active_index(), 2);
    assert_eq!(s.folder().cloned(), Some("other".into()));
}
#[test]
fn tree_click_outside_own_root_replaces_list_tab_without_changing_designated_folders() {
    // Covers both favorite own-root (`root/fav2` -> `root/other`) and recent own-root (`root/a` -> `root/b`)
    // while keeping `opened == ["root"]` untouched.
    for (case, setup_own_root, child_step, target) in [
        (
            "outside favorite own-root",
            ViewerCommand::BackgroundFavorite("root/fav2".into()),
            Some("root/fav2/child"),
            "root/other",
        ),
        (
            "outside recent own-root to sibling",
            ViewerCommand::OpenRecent("root/a".into()),
            None,
            "root/b",
        ),
    ] {
        let (mut s, _, _) = setup();
        s.execute(ViewerCommand::OpenRoot("root".into()));
        s.poll();
        s.execute(ViewerCommand::AddFavorite("root/fav2".into()));
        s.execute(setup_own_root);
        s.poll();
        if s.active_index() == 0 && s.tab_count() == 2 {
            s.execute(ViewerCommand::SelectTab(1));
        }
        s.execute(ViewerCommand::CloseTab(0));
        assert_eq!(s.tab_count(), 1, "{case}");
        if let Some(child) = child_step {
            s.execute(ViewerCommand::OpenFolder(child.into()));
            s.poll();
            assert_eq!(s.root().cloned(), Some("root/fav2".into()), "{case}");
            assert_eq!(s.folder().cloned(), Some(child.into()), "{case}");
        }
        s.execute(ViewerCommand::OpenFolder(target.into()));
        s.poll();
        assert_eq!(s.tab_count(), 1, "{case}");
        assert_eq!(s.root().cloned(), Some(target.into()), "{case}");
        assert_eq!(s.folder().cloned(), Some(target.into()), "{case}");
        assert_eq!(
            s.opened().cloned().collect::<Vec<_>>(),
            vec![PathBuf::from("root")],
            "{case}"
        );
    }
}
#[test]
fn different_group_replaces_the_current_folder_tab() {
    let (mut s, _, _) = setup();
    s.execute(ViewerCommand::OpenFavorite("root/child".into()));
    s.poll();
    s.execute(ViewerCommand::AddFavorite("root/child".into()));
    s.execute(ViewerCommand::OpenOpened("root".into()));
    s.poll();
    assert_eq!(s.tab_count(), 1);
    assert_eq!(s.active_index(), 0);
    assert_eq!(s.root().cloned(), Some("root".into()));
    assert_eq!(s.folder().cloned(), Some("root".into()));
    assert_eq!(s.opened().count(), 0);
    assert_eq!(s.favorites().count(), 1);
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

mod ordering {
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
            epoch: s.generation(),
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
            vec![Call::SetVolume(0.5), Call::Save]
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

mod picking_table {
    use super::super::{
        ViewerCommand, ViewerService,
        harness::{Call, FakeIo, Saved, folder, setup},
    };
    use crate::{ports::BackgroundEvent, settings::NavGroup};
    use pixhive_domain::{
        navigation::Step,
        viewing::{Direction, DisplayMode},
    };
    use std::{cell::RefCell, path::PathBuf, rc::Rc};

    #[derive(Clone, Copy)]
    enum ActiveMode {
        List,
        Image,
        Media,
    }

    #[derive(Debug, PartialEq)]
    struct Snapshot {
        root: Option<PathBuf>,
        folder: Option<PathBuf>,
        viewing: bool,
        selected: Option<usize>,
        list_selection: Option<usize>,
        tab_count: usize,
        active: usize,
        favorites: Vec<PathBuf>,
        opened: Vec<PathBuf>,
        recent: Vec<PathBuf>,
        tree_open: Option<PathBuf>,
        favorites_group_open: bool,
        opened_group_open: bool,
        display_mode: DisplayMode,
        thumbnail_edge: u32,
        media_playing: bool,
        media_position_ms: i64,
        media_volume_pct: i32,
        picking: bool,
    }

    fn snapshot(s: &ViewerService) -> Snapshot {
        Snapshot {
            root: s.root().cloned(),
            folder: s.folder().cloned(),
            viewing: s.state().viewing,
            selected: s.state().selected,
            list_selection: s.list_selection(),
            tab_count: s.tab_count(),
            active: s.active_index(),
            favorites: s.favorites().cloned().collect(),
            opened: s.opened().cloned().collect(),
            recent: s.recent().cloned().collect(),
            tree_open: s.tree_open().cloned(),
            favorites_group_open: s.group_open(NavGroup::Favorites),
            opened_group_open: s.group_open(NavGroup::Opened),
            display_mode: s.display_mode(),
            thumbnail_edge: s.thumbnail_edge(),
            media_playing: s.media().playing,
            media_position_ms: (s.media().position * 1000.).round() as i64,
            media_volume_pct: (s.media().volume * 100.).round() as i32,
            picking: s.is_picking(),
        }
    }

    /// Exhaustive classification derived directly from `ViewerService::execute` guards in `service.rs`.
    /// No `_ =>` wildcard: adding a new `ViewerCommand` forces updating this table.
    fn allowed_while_picking(cmd: &ViewerCommand) -> bool {
        match cmd {
            ViewerCommand::OpenRoot(_)
            | ViewerCommand::CollapseTree(_)
            | ViewerCommand::ShowList
            | ViewerCommand::Next
            | ViewerCommand::Previous
            | ViewerCommand::MoveSelection(_)
            | ViewerCommand::Seek(_)
            | ViewerCommand::TogglePlayback
            | ViewerCommand::ToggleMute
            | ViewerCommand::SeekMedia(_)
            | ViewerCommand::SetVolume(_)
            | ViewerCommand::SetDisplayMode(_) => true,

            ViewerCommand::OpenFavorite(_)
            | ViewerCommand::OpenOpened(_)
            | ViewerCommand::OpenRecent(_)
            | ViewerCommand::BackgroundFavorite(_)
            | ViewerCommand::BackgroundOpened(_)
            | ViewerCommand::Navigate(_)
            | ViewerCommand::ToggleFavorite(_)
            | ViewerCommand::AddFavorite(_)
            | ViewerCommand::RemoveFavorite(_)
            | ViewerCommand::RemoveOpened(_)
            | ViewerCommand::ToggleGroup(_)
            | ViewerCommand::OpenFavoritesIndex
            | ViewerCommand::OpenOpenedIndex
            | ViewerCommand::BackgroundFolder(_)
            | ViewerCommand::BackgroundItem(_)
            | ViewerCommand::ToggleBranch { .. }
            | ViewerCommand::OpenFolder(_)
            | ViewerCommand::OpenInExplorer(_)
            | ViewerCommand::PickFolder
            | ViewerCommand::SelectTab(_)
            | ViewerCommand::MoveTab(..)
            | ViewerCommand::CloseTab(_)
            | ViewerCommand::NewHomeTab
            | ViewerCommand::OpenItem(_)
            | ViewerCommand::SetThumbnailEdge(_)
            | ViewerCommand::RefreshFolder
            | ViewerCommand::StepMedia(_) => false,
        }
    }

    fn prepare(mode: ActiveMode) -> (ViewerService, Rc<RefCell<FakeIo>>, Rc<RefCell<Saved>>) {
        let (mut s, io, saved) = setup();
        s.execute(ViewerCommand::OpenRoot("root".into()));
        s.poll();
        s.execute(ViewerCommand::OpenFolder("root/sub".into()));
        s.poll();
        folder(&io, s.generation(), "root/sub", 4);
        if let BackgroundEvent::Folder { contents, .. } = &mut io.borrow_mut().events[0] {
            contents.folders.push("root/sub/nested".into());
            contents.media.extend([
                PathBuf::from("root/sub/a.mp4"),
                PathBuf::from("root/sub/b.mp4"),
            ]);
        }
        s.poll();
        s.execute(ViewerCommand::AddFavorite("root/fav".into()));
        s.execute(ViewerCommand::BackgroundFolder("root".into()));
        s.poll();
        s.execute(ViewerCommand::ToggleBranch {
            group: NavGroup::Opened,
            path: "root".into(),
        });

        match mode {
            ActiveMode::List => {
                // Move list selection to index 1 so both `Next` and `Previous` would change state.
                s.execute(ViewerCommand::Next);
            }
            ActiveMode::Image => {
                // Open image index 1 (item index: 1 folder + 2 media + 1 = 4) in foreground tab,
                // then return to list and open via `view`? `OpenItem(4)` opens an image tab at index 1.
                // To also let `ShowList` transition back in-tab, open a document or test `ShowList` via `view`:
                // For `Image`, `OpenItem(4)` creates a foreground image tab (`selected = Some(1)`),
                // and for `ShowList` we check from a tab that has list history (or Media mode covers `ShowList`).
                s.execute(ViewerCommand::OpenItem(4));
                s.poll();
            }
            ActiveMode::Media => {
                // Item index 1 is `root/sub/a.mp4` (after 1 folder). Opens in the same tab with Back history to list!
                s.execute(ViewerCommand::OpenItem(1));
                s.poll();
                s.poll();
            }
        }

        s.execute(ViewerCommand::PickFolder);
        assert!(s.is_picking());
        io.borrow_mut().take_calls();
        (s, io, saved)
    }

    #[test]
    fn picking_permission_table_covers_every_command_variant() {
        let cases: &[(&str, ActiveMode, ViewerCommand)] = &[
            (
                "OpenRoot",
                ActiveMode::List,
                ViewerCommand::OpenRoot("other".into()),
            ),
            (
                "OpenFavorite",
                ActiveMode::List,
                ViewerCommand::OpenFavorite("root/fav".into()),
            ),
            (
                "OpenOpened",
                ActiveMode::List,
                ViewerCommand::OpenOpened("root".into()),
            ),
            (
                "OpenRecent",
                ActiveMode::List,
                ViewerCommand::OpenRecent("root".into()),
            ),
            (
                "BackgroundFavorite",
                ActiveMode::List,
                ViewerCommand::BackgroundFavorite("root/fav".into()),
            ),
            (
                "BackgroundOpened",
                ActiveMode::List,
                ViewerCommand::BackgroundOpened("root".into()),
            ),
            (
                "Navigate(Back)",
                ActiveMode::List,
                ViewerCommand::Navigate(Step::Back),
            ),
            (
                "Navigate(Up)",
                ActiveMode::Image,
                ViewerCommand::Navigate(Step::Up),
            ),
            (
                "ToggleFavorite",
                ActiveMode::List,
                ViewerCommand::ToggleFavorite("root/sub".into()),
            ),
            (
                "AddFavorite",
                ActiveMode::List,
                ViewerCommand::AddFavorite("root/sub".into()),
            ),
            (
                "RemoveFavorite",
                ActiveMode::List,
                ViewerCommand::RemoveFavorite("root/fav".into()),
            ),
            (
                "RemoveOpened",
                ActiveMode::List,
                ViewerCommand::RemoveOpened("root".into()),
            ),
            (
                "CollapseTree",
                ActiveMode::List,
                ViewerCommand::CollapseTree(NavGroup::Opened),
            ),
            (
                "ToggleGroup",
                ActiveMode::List,
                ViewerCommand::ToggleGroup(NavGroup::Opened),
            ),
            (
                "OpenFavoritesIndex",
                ActiveMode::List,
                ViewerCommand::OpenFavoritesIndex,
            ),
            (
                "OpenOpenedIndex",
                ActiveMode::List,
                ViewerCommand::OpenOpenedIndex,
            ),
            (
                "BackgroundFolder",
                ActiveMode::List,
                ViewerCommand::BackgroundFolder("root/sub/nested".into()),
            ),
            (
                "BackgroundItem",
                ActiveMode::List,
                ViewerCommand::BackgroundItem(3),
            ),
            (
                "ToggleBranch",
                ActiveMode::List,
                ViewerCommand::ToggleBranch {
                    group: NavGroup::Opened,
                    path: "root/sub".into(),
                },
            ),
            (
                "OpenFolder",
                ActiveMode::List,
                ViewerCommand::OpenFolder("root/sub/nested".into()),
            ),
            (
                "OpenInExplorer",
                ActiveMode::List,
                ViewerCommand::OpenInExplorer("root/sub".into()),
            ),
            ("PickFolder", ActiveMode::List, ViewerCommand::PickFolder),
            ("SelectTab", ActiveMode::List, ViewerCommand::SelectTab(1)),
            ("MoveTab", ActiveMode::List, ViewerCommand::MoveTab(0, 1)),
            ("CloseTab", ActiveMode::List, ViewerCommand::CloseTab(1)),
            ("OpenItem", ActiveMode::List, ViewerCommand::OpenItem(3)),
            ("ShowList", ActiveMode::Media, ViewerCommand::ShowList),
            ("Next (list)", ActiveMode::List, ViewerCommand::Next),
            ("Previous (list)", ActiveMode::List, ViewerCommand::Previous),
            ("Next (image)", ActiveMode::Image, ViewerCommand::Next),
            (
                "Previous (image)",
                ActiveMode::Image,
                ViewerCommand::Previous,
            ),
            (
                "MoveSelection",
                ActiveMode::List,
                ViewerCommand::MoveSelection(1),
            ),
            (
                "SetDisplayMode",
                ActiveMode::Image,
                ViewerCommand::SetDisplayMode(DisplayMode::ToLeft),
            ),
            (
                "SetThumbnailEdge",
                ActiveMode::List,
                ViewerCommand::SetThumbnailEdge(160),
            ),
            (
                "RefreshFolder",
                ActiveMode::List,
                ViewerCommand::RefreshFolder,
            ),
            ("Seek", ActiveMode::Image, ViewerCommand::Seek(3)),
            (
                "TogglePlayback",
                ActiveMode::Media,
                ViewerCommand::TogglePlayback,
            ),
            (
                "StepMedia",
                ActiveMode::Media,
                ViewerCommand::StepMedia(Direction::Next),
            ),
            ("ToggleMute", ActiveMode::Media, ViewerCommand::ToggleMute),
            (
                "SeekMedia",
                ActiveMode::Media,
                ViewerCommand::SeekMedia(0.5),
            ),
            (
                "SetVolume",
                ActiveMode::Media,
                ViewerCommand::SetVolume(0.4),
            ),
        ];

        for (case, mode, cmd) in cases {
            let expected_allowed = allowed_while_picking(cmd);
            let (mut s, io, saved) = prepare(*mode);
            let before_state = snapshot(&s);
            let before_writes = saved.borrow().writes;

            let cmd_copy = match cmd {
                ViewerCommand::OpenRoot(p) => ViewerCommand::OpenRoot(p.clone()),
                ViewerCommand::OpenFavorite(p) => ViewerCommand::OpenFavorite(p.clone()),
                ViewerCommand::OpenOpened(p) => ViewerCommand::OpenOpened(p.clone()),
                ViewerCommand::OpenRecent(p) => ViewerCommand::OpenRecent(p.clone()),
                ViewerCommand::BackgroundFavorite(p) => {
                    ViewerCommand::BackgroundFavorite(p.clone())
                }
                ViewerCommand::BackgroundOpened(p) => ViewerCommand::BackgroundOpened(p.clone()),
                ViewerCommand::Navigate(step) => ViewerCommand::Navigate(*step),
                ViewerCommand::ToggleFavorite(p) => ViewerCommand::ToggleFavorite(p.clone()),
                ViewerCommand::AddFavorite(p) => ViewerCommand::AddFavorite(p.clone()),
                ViewerCommand::RemoveFavorite(p) => ViewerCommand::RemoveFavorite(p.clone()),
                ViewerCommand::RemoveOpened(p) => ViewerCommand::RemoveOpened(p.clone()),
                ViewerCommand::CollapseTree(group) => ViewerCommand::CollapseTree(*group),
                ViewerCommand::ToggleGroup(g) => ViewerCommand::ToggleGroup(*g),
                ViewerCommand::OpenFavoritesIndex => ViewerCommand::OpenFavoritesIndex,
                ViewerCommand::OpenOpenedIndex => ViewerCommand::OpenOpenedIndex,
                ViewerCommand::BackgroundFolder(p) => ViewerCommand::BackgroundFolder(p.clone()),
                ViewerCommand::BackgroundItem(i) => ViewerCommand::BackgroundItem(*i),
                ViewerCommand::ToggleBranch { group, path } => ViewerCommand::ToggleBranch {
                    group: *group,
                    path: path.clone(),
                },
                ViewerCommand::OpenFolder(p) => ViewerCommand::OpenFolder(p.clone()),
                ViewerCommand::OpenInExplorer(p) => ViewerCommand::OpenInExplorer(p.clone()),
                ViewerCommand::PickFolder => ViewerCommand::PickFolder,
                ViewerCommand::SelectTab(i) => ViewerCommand::SelectTab(*i),
                ViewerCommand::MoveTab(a, b) => ViewerCommand::MoveTab(*a, *b),
                ViewerCommand::CloseTab(i) => ViewerCommand::CloseTab(*i),
                ViewerCommand::NewHomeTab => ViewerCommand::NewHomeTab,
                ViewerCommand::OpenItem(i) => ViewerCommand::OpenItem(*i),
                ViewerCommand::ShowList => ViewerCommand::ShowList,
                ViewerCommand::Next => ViewerCommand::Next,
                ViewerCommand::Previous => ViewerCommand::Previous,
                ViewerCommand::MoveSelection(d) => ViewerCommand::MoveSelection(*d),
                ViewerCommand::SetDisplayMode(m) => ViewerCommand::SetDisplayMode(*m),
                ViewerCommand::SetThumbnailEdge(e) => ViewerCommand::SetThumbnailEdge(*e),
                ViewerCommand::RefreshFolder => ViewerCommand::RefreshFolder,
                ViewerCommand::Seek(i) => ViewerCommand::Seek(*i),
                ViewerCommand::TogglePlayback => ViewerCommand::TogglePlayback,
                ViewerCommand::StepMedia(d) => ViewerCommand::StepMedia(*d),
                ViewerCommand::ToggleMute => ViewerCommand::ToggleMute,
                ViewerCommand::SeekMedia(r) => ViewerCommand::SeekMedia(*r),
                ViewerCommand::SetVolume(v) => ViewerCommand::SetVolume(*v),
            };

            s.execute(cmd_copy);
            let calls = io.borrow_mut().take_calls();
            let after_state = snapshot(&s);
            let after_writes = saved.borrow().writes;

            if !expected_allowed {
                assert_eq!(
                    after_state, before_state,
                    "{case}: state changed while picking"
                );
                assert_eq!(
                    calls,
                    Vec::<Call>::new(),
                    "{case}: port called while picking"
                );
                assert_eq!(
                    after_writes, before_writes,
                    "{case}: settings saved while picking"
                );
            } else {
                let changed = after_state != before_state
                    || !calls.is_empty()
                    || after_writes != before_writes;
                assert!(changed, "{case}: allowed command had no observable effect");
            }
        }
    }

    #[test]
    fn picked_some_and_none_clear_picking_and_unblock_guarded_commands() {
        // Picked(None) clears picking without changing folder, and subsequent guarded commands run.
        let (mut s, io, _) = prepare(ActiveMode::List);
        let folder_before = s.folder().cloned();
        io.borrow_mut().events.push(BackgroundEvent::Picked(None));
        s.poll();
        assert!(!s.is_picking(), "Picked(None) must clear picking");
        assert_eq!(s.folder().cloned(), folder_before);
        io.borrow_mut().take_calls();
        s.execute(ViewerCommand::SetThumbnailEdge(160));
        assert_eq!(s.thumbnail_edge(), 160);
        assert_eq!(io.borrow_mut().take_calls(), vec![Call::Save]);

        // Picked(Some(path)) clears picking, opens the chosen root, and allows guarded commands afterward.
        let (mut s, io, _) = prepare(ActiveMode::List);
        io.borrow_mut()
            .events
            .push(BackgroundEvent::Picked(Some("picked_root".into())));
        s.poll();
        assert!(!s.is_picking(), "Picked(Some) must clear picking");
        s.poll();
        assert_eq!(s.root().cloned(), Some(PathBuf::from("picked_root")));
        assert_eq!(s.folder().cloned(), Some(PathBuf::from("picked_root")));
        io.borrow_mut().take_calls();
        s.execute(ViewerCommand::RefreshFolder);
        assert_eq!(
            io.borrow_mut().take_calls(),
            vec![
                Call::SetScope("picked_root".into()),
                Call::ScanFolder(s.generation(), "picked_root".into()),
            ]
        );
    }
}

mod error_table {
    use super::super::{
        ViewerCommand, ViewerService,
        harness::{FakeBackend, FakeStore, folder, setup},
    };
    use crate::{
        loading::{ImageRequest, ImageResult},
        ports::BackgroundEvent,
        settings::SavedTab,
    };

    #[test]
    fn application_error_messages_match_current_output() {
        // 1. Folder open failure (`Visited { result: Err }`)
        {
            let (mut s, io, _) = setup();
            s.execute(ViewerCommand::OpenRoot("missing".into()));
            if let BackgroundEvent::Visited { result, .. } = &mut io.borrow_mut().events[0] {
                *result = Err(crate::error::ViewerError::FolderUnavailable);
            }
            s.poll();
            assert_eq!(s.error(), Some("フォルダを開けません。"), "visit error");
        }

        // 2. background_visit folder open failure
        {
            let (mut s, io, _) = setup();
            s.execute(ViewerCommand::OpenRecent("missing_recent".into()));
            if let BackgroundEvent::Visited { result, .. } = &mut io.borrow_mut().events[0] {
                *result = Err(crate::error::ViewerError::FolderUnavailable);
            }
            s.poll();
            assert_eq!(
                s.error(),
                Some("フォルダを開けません。"),
                "background visit error"
            );
        }

        // 3. Last folder unavailable on restore (`Destination::Restore` fails)
        {
            let (_, io, saved) = setup();
            {
                let mut st = saved.borrow_mut();
                st.settings.root = Some("last_root".into());
                st.settings.tabs = Some(vec![SavedTab {
                    folder: "last_root".into(),
                    ..Default::default()
                }]);
            }
            let mut s = ViewerService::new(
                Box::new(FakeBackend(io.clone())),
                Box::new(FakeStore(saved)),
            );
            if let BackgroundEvent::Visited { result, .. } = &mut io.borrow_mut().events[0] {
                *result = Err(crate::error::ViewerError::LastFolderUnavailable);
            }
            s.poll();
            assert_eq!(
                s.error(),
                Some("前回のフォルダを開けません。"),
                "restore folder error"
            );
        }

        // 4. Document has zero images (`Frames { result: Ok(empty) }` generated by Application)
        {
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
            io.borrow_mut().events.push(BackgroundEvent::Frames {
                generation: crate::ids::Generation::new(s.generation()),
                path: "r/empty.epub".into(),
                result: Ok(vec![]),
            });
            s.poll();
            assert_eq!(
                s.error(),
                Some("このファイルには画像がありません"),
                "empty document frames"
            );
        }

        // 5. Protected / broken document (`Frames { result: Err }`)
        for (case, err, msg) in [
            (
                "protected document",
                crate::error::ViewerError::Protected,
                "このファイルは保護されています。",
            ),
            (
                "unreadable document",
                crate::error::ViewerError::FileUnavailable(None),
                "ファイルを開けません。",
            ),
        ] {
            let (mut s, io, _) = setup();
            s.execute(ViewerCommand::OpenRoot("r".into()));
            s.poll();
            folder(&io, s.generation(), "r", 0);
            if let BackgroundEvent::Folder { contents, .. } = &mut io.borrow_mut().events[0] {
                contents.documents.push("r/book.epub".into());
            }
            s.poll();
            s.execute(ViewerCommand::OpenItem(0));
            s.poll();
            io.borrow_mut().events.push(BackgroundEvent::Frames {
                generation: crate::ids::Generation::new(s.generation()),
                path: "r/book.epub".into(),
                result: Err(err),
            });
            s.poll();
            assert_eq!(s.error(), Some(msg), "{case}");
        }

        // 6. Unreadable image (`BackgroundEvent::Image` with `Err`)
        // Note: `ViewerService::poll()` does NOT set `self.error` on `BackgroundEvent::Image(Err)`;
        // it forwards accepted `ImageResult`s to Presentation (`ImageCache`), keeping `service.error()` as `None`.
        {
            let (mut s, io, _) = setup();
            let req: ImageRequest = s.request("r/broken.png".into(), 256, 256);
            s.request_images(
                std::slice::from_ref(&req),
                std::slice::from_ref(&req),
                vec![req.clone()],
            );
            io.borrow_mut()
                .events
                .push(BackgroundEvent::Image(ImageResult {
                    request: req,
                    result: Err(crate::error::ViewerError::ImageUnreadable),
                }));
            let results = s.poll();
            assert_eq!(results.len(), 1, "image error returned from poll");
            assert_eq!(
                results[0].result.as_ref().err(),
                Some(&crate::error::ViewerError::ImageUnreadable),
                "image error text in ImageResult"
            );
            assert_eq!(s.error(), None, "service.error stays None on Image(Err)");
        }

        // 7. Explorer error (`BackgroundEvent::ExplorerOpened(Err)`)
        {
            let (mut s, io, _) = setup();
            io.borrow_mut()
                .events
                .push(BackgroundEvent::ExplorerOpened(Err(
                    crate::error::ViewerError::ExplorerUnavailable(None),
                )));
            s.poll();
            assert_eq!(
                s.error(),
                Some("エクスプローラーを開けません。"),
                "explorer error"
            );
        }

        // 8. Media playback error (`MediaSnapshot.error` synced during `poll()`)
        {
            let (mut s, io, _) = setup();
            s.execute(ViewerCommand::OpenRoot("r".into()));
            s.poll();
            folder(&io, s.generation(), "r", 0);
            if let BackgroundEvent::Folder { contents, .. } = &mut io.borrow_mut().events[0] {
                contents.media.push("r/clip.mp4".into());
            }
            s.poll();
            s.execute(ViewerCommand::OpenItem(0));
            s.poll();
            io.borrow_mut().media.error = Some(crate::error::ViewerError::PlaybackUnavailable);
            s.poll();
            assert_eq!(s.error(), Some("再生できません。"), "media snapshot error");
        }

        // 9. Settings load failure (`SettingsStore::load` returns `Err`)
        {
            let (_, io, saved) = setup();
            saved.borrow_mut().fail_next_load = Some("invalid settings".into());
            let s = ViewerService::new(Box::new(FakeBackend(io)), Box::new(FakeStore(saved)));
            assert_eq!(
                s.error(),
                Some("設定を読み込めません: invalid settings"),
                "settings load error"
            );
        }

        // 10. Settings save failure (`FakeStore::save` with `fail_next_save = true`)
        {
            let (mut s, _, saved) = setup();
            saved.borrow_mut().fail_next_save = true;
            s.execute(ViewerCommand::SetThumbnailEdge(160));
            assert_eq!(
                s.error(),
                Some("設定を保存できません: permission denied"),
                "settings save error"
            );
        }
    }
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
        assert_eq!(s.error(), Some("再生できません。"));
    }
}
