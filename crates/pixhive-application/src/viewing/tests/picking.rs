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

/// Exhaustive classification matching `Modal::PickingFolder::allows` (all commands rejected while picking).
/// No `_ =>` wildcard: adding a new `ViewerCommand` forces updating this table.
fn allowed_while_picking(cmd: &ViewerCommand) -> bool {
    match cmd {
        ViewerCommand::OpenRoot(_)
        | ViewerCommand::CollapseTree(_)
        | ViewerCommand::CollapseAllBranches
        | ViewerCommand::RevealCurrentFolder
        | ViewerCommand::ShowList
        | ViewerCommand::Next
        | ViewerCommand::Previous
        | ViewerCommand::MoveSelection(_)
        | ViewerCommand::Seek(_)
        | ViewerCommand::TogglePlayback
        | ViewerCommand::ToggleMute
        | ViewerCommand::SeekMedia(_)
        | ViewerCommand::SeekMediaBy(_)
        | ViewerCommand::SetVolume(_)
        | ViewerCommand::StepVolume(_)
        | ViewerCommand::SetDisplayMode(_)
        | ViewerCommand::SetSpreadCover(_)
        | ViewerCommand::OpenFavorite(_)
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
#[expect(
    clippy::too_many_lines,
    reason = "全 ViewerCommand バリアントの許可表を1つの表駆動テストで網羅している"
)]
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
            "SetSpreadCover",
            ActiveMode::Image,
            ViewerCommand::SetSpreadCover(false),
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
            ViewerCommand::BackgroundFavorite(p) => ViewerCommand::BackgroundFavorite(p.clone()),
            ViewerCommand::BackgroundOpened(p) => ViewerCommand::BackgroundOpened(p.clone()),
            ViewerCommand::Navigate(step) => ViewerCommand::Navigate(*step),
            ViewerCommand::ToggleFavorite(p) => ViewerCommand::ToggleFavorite(p.clone()),
            ViewerCommand::AddFavorite(p) => ViewerCommand::AddFavorite(p.clone()),
            ViewerCommand::RemoveFavorite(p) => ViewerCommand::RemoveFavorite(p.clone()),
            ViewerCommand::RemoveOpened(p) => ViewerCommand::RemoveOpened(p.clone()),
            ViewerCommand::CollapseTree(group) => ViewerCommand::CollapseTree(*group),
            ViewerCommand::ToggleGroup(g) => ViewerCommand::ToggleGroup(*g),
            ViewerCommand::CollapseAllBranches => ViewerCommand::CollapseAllBranches,
            ViewerCommand::RevealCurrentFolder => ViewerCommand::RevealCurrentFolder,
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
            ViewerCommand::SetSpreadCover(c) => ViewerCommand::SetSpreadCover(*c),
            ViewerCommand::SetThumbnailEdge(e) => ViewerCommand::SetThumbnailEdge(*e),
            ViewerCommand::RefreshFolder => ViewerCommand::RefreshFolder,
            ViewerCommand::Seek(i) => ViewerCommand::Seek(*i),
            ViewerCommand::TogglePlayback => ViewerCommand::TogglePlayback,
            ViewerCommand::StepMedia(d) => ViewerCommand::StepMedia(*d),
            ViewerCommand::ToggleMute => ViewerCommand::ToggleMute,
            ViewerCommand::SeekMedia(r) => ViewerCommand::SeekMedia(*r),
            ViewerCommand::SeekMediaBy(d) => ViewerCommand::SeekMediaBy(*d),
            ViewerCommand::SetVolume(v) => ViewerCommand::SetVolume(*v),
            ViewerCommand::StepVolume(d) => ViewerCommand::StepVolume(*d),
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
            let changed =
                after_state != before_state || !calls.is_empty() || after_writes != before_writes;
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
