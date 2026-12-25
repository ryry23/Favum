use super::super::{
    ViewerCommand,
    harness::{folder, setup},
};
use favum_domain::navigation::Step;
use std::path::PathBuf;

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "単一一覧タブでのフォルダクリック再利用ルールを表駆動で網羅している"
)]
fn folder_click_reuse_table_on_single_list_tab() {
    // Table of clicks starting from the exact same initial state:
    // 1 active list tab with `root = "root"`, `folder = "root/child"`, `roots = ["root"]`, `bookmarks = ["root/fav"]`, scroll offset = 40.
    enum Click {
        OpenLibrary(&'static str),
        BackgroundLibrary(&'static str),
        OpenBookmark(&'static str),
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
            "OpenLibrary on current folder is a no-op and preserves scroll offset",
            Click::OpenLibrary("root/child"),
            TabOutcome {
                tab_count: 1,
                active: 0,
                root: "root/child",
                folder: "root/child",
                preserves_offset: false,
            },
        ),
        (
            "OpenLibrary on ancestor root reuses the list tab under the same root",
            Click::OpenLibrary("root"),
            TabOutcome {
                tab_count: 1,
                active: 0,
                root: "root",
                folder: "root",
                preserves_offset: false,
            },
        ),
        (
            "OpenLibrary on sibling outside ancestor/descendant replaces root on the list tab",
            Click::OpenLibrary("root/other"),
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
            "OpenBookmark on unrelated path opens as temporary root",
            Click::OpenBookmark("fav_other"),
            TabOutcome {
                tab_count: 1,
                active: 0,
                root: "fav_other",
                folder: "fav_other",
                preserves_offset: false,
            },
        ),
        (
            "BackgroundLibrary appends a background tab with its own root without switching active",
            Click::BackgroundLibrary("root/child"),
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
        s.execute(ViewerCommand::AddBookmark("root/fav".into()));
        s.execute(ViewerCommand::OpenFolder("root/child".into()));
        s.poll();
        s.remember_offset(40.);
        io.borrow_mut().events.clear();

        match *click {
            Click::OpenLibrary(p) => s.execute(ViewerCommand::OpenLibrary(p.into())),
            Click::BackgroundLibrary(p) => s.execute(ViewerCommand::BackgroundLibrary(p.into())),
            Click::OpenBookmark(p) => s.execute(ViewerCommand::OpenBookmark(p.into())),
            Click::OpenFolder(p) => s.execute(ViewerCommand::OpenFolder(p.into())),
        }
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
        if matches!(click, Click::BackgroundLibrary("root/child")) {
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
    s.execute(ViewerCommand::OpenLibrary("root".into()));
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
    s.execute(ViewerCommand::BackgroundBookmark("shared".into()));
    s.poll();
    s.execute(ViewerCommand::BackgroundBookmark("other".into()));
    s.poll();
    s.execute(ViewerCommand::SelectTab(1));
    assert_eq!(s.tab_count(), 3);
    assert_eq!(s.active_index(), 1);
    s.execute(ViewerCommand::OpenBookmark("shared".into()));
    assert_eq!(s.tab_count(), 3);
    assert_eq!(s.active_index(), 1);
    assert_eq!(s.folder().cloned(), Some("other".into()));
    for index in (0..3).rev() {
        s.execute(ViewerCommand::CloseTab(index));
    }
    s.execute(ViewerCommand::OpenRoot("shared".into()));
    s.poll();
    s.execute(ViewerCommand::BackgroundBookmark("shared".into()));
    s.poll();
    s.execute(ViewerCommand::SelectTab(1));
    s.execute(ViewerCommand::BackgroundBookmark("other".into()));
    s.poll();
    s.execute(ViewerCommand::SelectTab(2));
    s.execute(ViewerCommand::OpenBookmark("shared".into()));
    assert_eq!(s.tab_count(), 3);
    assert_eq!(s.active_index(), 2);
    assert_eq!(s.folder().cloned(), Some("other".into()));
}
#[test]
fn tree_click_outside_own_root_replaces_list_tab_without_changing_library_roots() {
    for (case, setup_own_root, child_step, target) in [
        (
            "outside bookmark own-root",
            ViewerCommand::BackgroundLibrary("root/fav2".into()),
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
        s.execute(ViewerCommand::AddBookmark("root/fav2".into()));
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
            s.roots().cloned().collect::<Vec<_>>(),
            vec![PathBuf::from("root")],
            "{case}"
        );
    }
}
#[test]
fn opening_library_replaces_the_current_folder_tab() {
    let (mut s, _, _) = setup();
    s.execute(ViewerCommand::OpenBookmark("root/child".into()));
    s.poll();
    s.execute(ViewerCommand::AddBookmark("root/child".into()));
    s.execute(ViewerCommand::OpenLibrary("root".into()));
    s.poll();
    assert_eq!(s.tab_count(), 1);
    assert_eq!(s.active_index(), 0);
    assert_eq!(s.root().cloned(), Some("root".into()));
    assert_eq!(s.folder().cloned(), Some("root".into()));
    assert_eq!(s.roots().count(), 0);
    assert_eq!(s.bookmarks().count(), 1);
}

#[test]
fn back_returns_to_home_when_opened_from_home() {
    let (mut s, _, _) = setup();
    s.execute(ViewerCommand::OpenHome);
    assert!(s.is_home());
    assert!(!s.can_navigate(Step::Back));

    s.execute(ViewerCommand::OpenLibrary("root".into()));
    s.poll();
    assert!(!s.is_home());
    assert!(s.can_navigate(Step::Back));

    // Navigating into a subfolder: first Back returns to root, second Back returns to Home.
    s.execute(ViewerCommand::OpenFolder("root/sub".into()));
    s.poll();
    assert_eq!(s.folder().cloned(), Some("root/sub".into()));
    s.execute(ViewerCommand::Navigate(Step::Back));
    s.poll();
    assert!(!s.is_home());
    assert_eq!(s.folder().cloned(), Some("root".into()));
    assert!(s.can_navigate(Step::Back));

    s.execute(ViewerCommand::Navigate(Step::Back));
    assert!(s.is_home());
    assert!(s.can_navigate(Step::Back));
    assert!(!s.can_navigate(Step::Forward));

    s.execute(ViewerCommand::Navigate(Step::Back));
    assert!(!s.is_home());
    assert_eq!(s.folder().cloned(), Some("root".into()));
    assert!(s.can_navigate(Step::Forward));

    s.execute(ViewerCommand::Navigate(Step::Forward));
    assert!(s.is_home());

    // Opening a root while already on a folder tab does not return to Home on Back.
    s.execute(ViewerCommand::OpenLibrary("root".into()));
    s.poll();
    s.execute(ViewerCommand::OpenLibrary("other".into()));
    s.poll();
    assert!(!s.can_navigate(Step::Back));
}

#[test]
fn open_home_keeps_folder_history_and_restores_on_back() {
    let (mut s, _, _) = setup();
    s.execute(ViewerCommand::OpenRoot("root".into()));
    s.poll();
    s.execute(ViewerCommand::OpenFolder("root/sub".into()));
    s.poll();
    s.remember_offset(48.);
    assert_eq!(s.folder().cloned(), Some("root/sub".into()));
    assert!(s.can_navigate(Step::Back));

    s.execute(ViewerCommand::OpenHome);
    assert!(s.is_home());
    assert_eq!(s.root(), None);
    assert_eq!(s.folder(), None);
    assert!(s.can_navigate(Step::Back));
    assert!(!s.can_navigate(Step::Forward));

    s.execute(ViewerCommand::Navigate(Step::Back));
    assert!(!s.is_home());
    assert_eq!(s.root().cloned(), Some("root".into()));
    assert_eq!(s.folder().cloned(), Some("root/sub".into()));
    assert_eq!(s.restore_position().0, 48.);
    assert!(s.can_navigate(Step::Back));
    assert!(s.can_navigate(Step::Forward));

    s.execute(ViewerCommand::Navigate(Step::Back));
    s.poll();
    assert_eq!(s.folder().cloned(), Some("root".into()));
    assert!(s.can_navigate(Step::Forward));

    s.execute(ViewerCommand::Navigate(Step::Forward));
    s.poll();
    assert_eq!(s.folder().cloned(), Some("root/sub".into()));
    s.execute(ViewerCommand::Navigate(Step::Forward));
    assert!(s.is_home());
}

#[test]
fn open_home_from_image_back_restores_image() {
    let (mut s, io, _) = setup();
    s.execute(ViewerCommand::OpenRoot("root".into()));
    s.poll();
    folder(&io, s.generation(), "root", 1);
    s.poll();
    s.execute(ViewerCommand::OpenItem(0));
    assert!(s.state().viewing);
    let image = s.viewing_path().cloned();

    s.execute(ViewerCommand::OpenHome);
    assert!(s.is_home());
    assert!(s.can_navigate(Step::Back));

    s.execute(ViewerCommand::Navigate(Step::Back));
    assert!(!s.is_home());
    assert!(s.state().viewing);
    assert_eq!(s.viewing_path().cloned(), image);
    assert!(s.can_navigate(Step::Forward));

    s.execute(ViewerCommand::Navigate(Step::Forward));
    assert!(s.is_home());
}

#[test]
fn browsing_after_returning_from_home_drops_forward_home() {
    let (mut s, _, _) = setup();
    s.execute(ViewerCommand::OpenRoot("root".into()));
    s.poll();
    s.execute(ViewerCommand::OpenHome);
    s.execute(ViewerCommand::Navigate(Step::Back));
    assert_eq!(s.folder().cloned(), Some("root".into()));
    assert!(s.can_navigate(Step::Forward));

    s.execute(ViewerCommand::OpenFolder("root/sub".into()));
    s.poll();
    assert_eq!(s.folder().cloned(), Some("root/sub".into()));
    assert!(!s.can_navigate(Step::Forward));
    s.execute(ViewerCommand::Navigate(Step::Back));
    s.poll();
    assert_eq!(s.folder().cloned(), Some("root".into()));
    assert!(!s.is_home());
}
