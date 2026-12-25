use super::super::super::harness::{folder, setup};
use crate::viewing::ViewerCommand;
use favum_domain::navigation::Step;

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "5種類のタブ種別×全操作の表駆動テストを1つの表で見通しよく保っている"
)]
fn tab_kind_operation_table_covers_all_five_kinds() {
    use crate::{ports::BackgroundEvent, viewing::TabKind};
    use ViewerCommand::*;
    use favum_domain::{image::ImageMetadata, viewing::DisplayMode};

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
    // - Home: active tab is Home (2 bookmarks: `root/fav_a`, `root/fav_b`)
    // - Image: active tab opened from `root/sub` via `OpenItem(4)` (image index 1 of 3); note `tab_count == 3`, so we close tab 1 to keep `tab_count == 2` and active == 1!
    // - Document: active tab opened `root/sub/book.epub` in-place via `OpenItem(1)` with 3 frames loaded, at frame 1
    // - Media: active tab opened `root/sub/clip.mp4` in-place via `OpenItem(2)`
    let build = |kind: TabKind| {
        let (mut s, io, _) = setup();
        s.execute(OpenRoot("root".into()));
        s.poll();
        s.execute(AddBookmark("root/fav_a".into()));
        s.execute(AddBookmark("root/fav_b".into()));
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
                s.execute(CloseTab(1));
            }
            TabKind::Folder => {
                s.execute(Next); // None (default 0) + 1 => selection = Some(1)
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
            "Folder: OpenItem(media) opens Media in the same tab",
            TabKind::Folder,
            Op::OpenItem(2),
            Expected {
                kind: TabKind::Media,
                viewing: true,
                selected: Some(0),
                list_selection: Some(2),
                tab_count: 2,
                can_back: false,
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
            "Document: Up returns to folder list in the same tab",
            TabKind::Document,
            Op::Up,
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
                can_back: false,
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
                can_back: false,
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
                can_back: false,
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
            "Media: Back is ignored when no previous media exists",
            TabKind::Media,
            Op::Back,
            Expected {
                kind: TabKind::Media,
                viewing: true,
                selected: Some(0),
                list_selection: Some(2),
                tab_count: 2,
                can_back: false,
                can_up: true,
            },
        ),
        (
            "Media: Up returns to folder list in the same tab",
            TabKind::Media,
            Op::Up,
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
            "Media: OpenItem is ignored while viewing media",
            TabKind::Media,
            Op::OpenItem(3),
            Expected {
                kind: TabKind::Media,
                viewing: true,
                selected: Some(0),
                list_selection: Some(2),
                tab_count: 2,
                can_back: false,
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
                can_back: false,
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
