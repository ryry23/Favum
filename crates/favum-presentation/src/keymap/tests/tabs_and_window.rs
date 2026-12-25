use super::*;

#[test]
fn escape_keys() {
    let cases: &[KeyCase<'_>] = &[
        // Escape closes overlays, exits fullscreen, returns to list, or navigates up on list
        (
            "Escape on list navigates up",
            "escape",
            NONE,
            false,
            base_list(),
            Some(KeyAction::Command {
                command: ViewerCommand::Navigate(Step::Up),
                reveal_list: false,
            }),
        ),
        (
            "Escape held on list ignored",
            "escape",
            NONE,
            true,
            base_list(),
            None,
        ),
        (
            "Escape on home ignored",
            "escape",
            NONE,
            false,
            KeyContext {
                is_home: true,
                ..base_list()
            },
            None,
        ),
        (
            "Escape while picking on list ignored",
            "escape",
            NONE,
            false,
            KeyContext {
                picking: true,
                ..base_list()
            },
            None,
        ),
        (
            "Escape with Ctrl on list ignored",
            "escape",
            CTRL,
            false,
            base_list(),
            None,
        ),
        (
            "Escape while menu open",
            "escape",
            NONE,
            false,
            KeyContext {
                menu_open: true,
                ..base_image(DisplayMode::Single)
            },
            Some(KeyAction::Escape),
        ),
        (
            "Escape while menu open on home",
            "escape",
            NONE,
            false,
            KeyContext {
                menu_open: true,
                is_home: true,
                ..base_list()
            },
            Some(KeyAction::Escape),
        ),
        (
            "Escape in fullscreen",
            "escape",
            NONE,
            false,
            KeyContext {
                fullscreen: true,
                ..base_image(DisplayMode::Single)
            },
            Some(KeyAction::Escape),
        ),
        (
            "Escape dismisses error on list before navigating up",
            "escape",
            NONE,
            false,
            KeyContext {
                has_error: true,
                ..base_list()
            },
            Some(KeyAction::Escape),
        ),
        (
            "Home Enter opens selected card",
            "enter",
            NONE,
            false,
            KeyContext {
                is_home: true,
                ..base_list()
            },
            Some(KeyAction::HomeOpen),
        ),
        (
            "Home Down moves selection",
            "down",
            NONE,
            false,
            KeyContext {
                is_home: true,
                ..base_list()
            },
            Some(KeyAction::HomeMove(HomeMove::Down)),
        ),
    ];
    assert_cases(cases);
}

#[test]
fn fullscreen_keys() {
    let cases: &[KeyCase<'_>] = &[
        // F (fullscreen toggle) & held ignore
        (
            "F toggles fullscreen while viewing image",
            "f",
            NONE,
            false,
            base_image(DisplayMode::Single),
            Some(KeyAction::ToggleFullscreen),
        ),
        (
            "F toggles fullscreen while viewing media",
            "f",
            NONE,
            false,
            base_media(),
            Some(KeyAction::ToggleFullscreen),
        ),
        (
            "F held is ignored",
            "f",
            NONE,
            true,
            base_image(DisplayMode::Single),
            None,
        ),
        ("F ignored on list", "f", NONE, false, base_list(), None),
        (
            "F ignored while picking",
            "f",
            NONE,
            false,
            KeyContext {
                picking: true,
                ..base_image(DisplayMode::Single)
            },
            None,
        ),
        // Fullscreen ignores modifier keys and Backspace, but allows plain viewing keys
        (
            "Fullscreen ignores Ctrl+W",
            "w",
            CTRL,
            false,
            KeyContext {
                fullscreen: true,
                ..base_image(DisplayMode::Single)
            },
            None,
        ),
        (
            "Fullscreen ignores Ctrl+O",
            "o",
            CTRL,
            false,
            KeyContext {
                fullscreen: true,
                ..base_image(DisplayMode::Single)
            },
            None,
        ),
        (
            "Fullscreen ignores Alt+Left",
            "left",
            ALT,
            false,
            KeyContext {
                fullscreen: true,
                ..base_image(DisplayMode::Single)
            },
            None,
        ),
        (
            "Fullscreen ignores Shift+Right",
            "right",
            SHIFT,
            false,
            KeyContext {
                fullscreen: true,
                ..base_image(DisplayMode::Single)
            },
            None,
        ),
        (
            "Fullscreen ignores Backspace",
            "backspace",
            NONE,
            false,
            KeyContext {
                fullscreen: true,
                ..base_image(DisplayMode::Single)
            },
            None,
        ),
        (
            "Fullscreen ignores F5",
            "f5",
            NONE,
            false,
            KeyContext {
                fullscreen: true,
                ..base_image(DisplayMode::Single)
            },
            None,
        ),
        (
            "Fullscreen allows plain Right",
            "right",
            NONE,
            false,
            KeyContext {
                fullscreen: true,
                ..base_image(DisplayMode::Single)
            },
            Some(KeyAction::Command {
                command: ViewerCommand::Next,
                reveal_list: false,
            }),
        ),
    ];
    assert_cases(cases);
}

#[test]
fn tab_and_zoom_keys_part1() {
    let cases: &[KeyCase<'_>] = &[
        // Tab management & thumbnail zoom with Ctrl
        (
            "Ctrl+W closes active tab",
            "w",
            CTRL,
            false,
            base_list(),
            Some(KeyAction::Command {
                command: ViewerCommand::CloseTab(1),
                reveal_list: false,
            }),
        ),
        (
            "Ctrl+Shift+T restores closed tab",
            "t",
            CTRL_SHIFT,
            false,
            base_list(),
            Some(KeyAction::Command {
                command: ViewerCommand::RestoreTab,
                reveal_list: false,
            }),
        ),
        (
            "Ctrl+T opens new home tab",
            "t",
            CTRL,
            false,
            base_list(),
            Some(KeyAction::Command {
                command: ViewerCommand::NewHomeTab,
                reveal_list: false,
            }),
        ),
        (
            "Ctrl+T ignored in fullscreen",
            "t",
            CTRL,
            false,
            KeyContext {
                fullscreen: true,
                ..base_image(DisplayMode::Single)
            },
            None,
        ),
        (
            "Ctrl+T ignored while picking",
            "t",
            CTRL,
            false,
            KeyContext {
                picking: true,
                ..base_list()
            },
            None,
        ),
    ];
    assert_cases(cases);
}

#[test]
fn tab_number_and_switch_keys() {
    let cases: &[KeyCase<'_>] = &[
        (
            "Ctrl+1 selects first tab",
            "1",
            CTRL,
            false,
            base_list(),
            Some(KeyAction::Command {
                command: ViewerCommand::SelectTab(0),
                reveal_list: false,
            }),
        ),
        (
            "Ctrl+3 selects third tab",
            "3",
            CTRL,
            false,
            base_list(),
            Some(KeyAction::Command {
                command: ViewerCommand::SelectTab(2),
                reveal_list: false,
            }),
        ),
        (
            "Ctrl+4 ignored when tab does not exist",
            "4",
            CTRL,
            false,
            base_list(),
            None,
        ),
        (
            "Ctrl+9 selects last tab",
            "9",
            CTRL,
            false,
            base_list(),
            Some(KeyAction::Command {
                command: ViewerCommand::SelectTab(2),
                reveal_list: false,
            }),
        ),
        (
            "Ctrl+9 ignored in fullscreen",
            "9",
            CTRL,
            false,
            KeyContext {
                fullscreen: true,
                ..base_image(DisplayMode::Single)
            },
            None,
        ),
        (
            "Ctrl+Shift+T ignored in fullscreen",
            "t",
            CTRL_SHIFT,
            false,
            KeyContext {
                fullscreen: true,
                ..base_image(DisplayMode::Single)
            },
            None,
        ),
        (
            "Ctrl+Shift+T ignored when menu is open",
            "t",
            CTRL_SHIFT,
            false,
            KeyContext {
                menu_open: true,
                ..base_list()
            },
            None,
        ),
        (
            "Ctrl+W ignored when tab_count == 0",
            "w",
            CTRL,
            false,
            KeyContext {
                tab_count: 0,
                ..base_list()
            },
            None,
        ),
        (
            "Ctrl+Tab selects next tab with wrap",
            "tab",
            CTRL,
            false,
            KeyContext {
                active_index: 2,
                tab_count: 3,
                ..base_list()
            },
            Some(KeyAction::Command {
                command: ViewerCommand::SelectTab(0),
                reveal_list: false,
            }),
        ),
        (
            "Ctrl+Shift+Tab selects previous tab with wrap",
            "tab",
            CTRL_SHIFT,
            false,
            KeyContext {
                active_index: 0,
                tab_count: 3,
                ..base_list()
            },
            Some(KeyAction::Command {
                command: ViewerCommand::SelectTab(2),
                reveal_list: false,
            }),
        ),
    ];
    assert_cases(cases);
}

#[test]
fn tab_and_zoom_keys_part2() {
    let cases: &[KeyCase<'_>] = &[
        (
            "Ctrl+= steps thumbnails +1 on list",
            "=",
            CTRL,
            false,
            base_list(),
            Some(KeyAction::StepThumbnails(1)),
        ),
        (
            "Ctrl++ steps thumbnails +1 on list",
            "+",
            CTRL,
            false,
            base_list(),
            Some(KeyAction::StepThumbnails(1)),
        ),
        (
            "Ctrl+- steps thumbnails -1 on list",
            "-",
            CTRL,
            false,
            base_list(),
            Some(KeyAction::StepThumbnails(-1)),
        ),
        (
            "Ctrl+0 resets thumbnail edge on list",
            "0",
            CTRL,
            false,
            base_list(),
            Some(KeyAction::ApplyThumbnailEdge(THUMBNAIL_EDGE)),
        ),
        (
            "Ctrl+= ignored while viewing image",
            "=",
            CTRL,
            false,
            base_image(DisplayMode::Single),
            None,
        ),
        (
            "Ctrl+Shift+= ignored because not control_only",
            "=",
            CTRL_SHIFT,
            false,
            base_list(),
            None,
        ),
        (
            "Ctrl+O opens folder picker even when tab_count == 0",
            "o",
            CTRL,
            false,
            KeyContext {
                tab_count: 0,
                ..base_list()
            },
            Some(KeyAction::Command {
                command: ViewerCommand::PickFolder,
                reveal_list: false,
            }),
        ),
        (
            "Ctrl+B toggles sidebar on list",
            "b",
            CTRL,
            false,
            base_list(),
            Some(KeyAction::Command {
                command: ViewerCommand::ToggleSidebar,
                reveal_list: false,
            }),
        ),
        (
            "Ctrl+B ignored in fullscreen",
            "b",
            CTRL,
            false,
            KeyContext {
                fullscreen: true,
                ..base_image(DisplayMode::Single)
            },
            None,
        ),
        (
            "Ctrl+B ignored while picking",
            "b",
            CTRL,
            false,
            KeyContext {
                picking: true,
                ..base_list()
            },
            None,
        ),
    ];
    assert_cases(cases);
}
