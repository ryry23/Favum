use super::*;

fn base_list() -> KeyContext {
    KeyContext {
        viewing: false,
        viewing_media: false,
        fullscreen: false,
        menu_open: false,
        picking: false,
        is_home: false,
        current_folder: Some(std::path::PathBuf::from("root/sub")),
        display_mode: DisplayMode::Single,
        tab_count: 3,
        active_index: 1,
        list_selection: Some(4),
        list_columns: 5,
    }
}

fn base_image(mode: DisplayMode) -> KeyContext {
    KeyContext {
        viewing: true,
        viewing_media: false,
        display_mode: mode,
        ..base_list()
    }
}

fn base_media() -> KeyContext {
    KeyContext {
        viewing: true,
        viewing_media: true,
        ..base_list()
    }
}

const NONE: KeyMods = KeyMods {
    control: false,
    alt: false,
    shift: false,
    platform: false,
    function: false,
};
const CTRL: KeyMods = KeyMods {
    control: true,
    ..NONE
};
const CTRL_SHIFT: KeyMods = KeyMods {
    control: true,
    shift: true,
    ..NONE
};
const ALT: KeyMods = KeyMods { alt: true, ..NONE };
const SHIFT: KeyMods = KeyMods {
    shift: true,
    ..NONE
};

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "キー・修飾キー・モード・ガードの網羅的な表駆動テストを1つの表にまとめている"
)]
fn keymap_table_covers_all_keys_modes_modifiers_and_guards() {
    type KeyCase<'a> = (
        &'a str,
        &'a str,
        KeyMods,
        bool,
        KeyContext,
        Option<KeyAction>,
    );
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
        // Menu open blocks every non-Escape key
        (
            "Menu open blocks Right",
            "right",
            NONE,
            false,
            KeyContext {
                menu_open: true,
                ..base_image(DisplayMode::Single)
            },
            None,
        ),
        (
            "Menu open blocks Ctrl+O",
            "o",
            CTRL,
            false,
            KeyContext {
                menu_open: true,
                ..base_list()
            },
            None,
        ),
        (
            "Menu open blocks F",
            "f",
            NONE,
            false,
            KeyContext {
                menu_open: true,
                ..base_image(DisplayMode::Single)
            },
            None,
        ),
        // Space (media playback) & held ignore
        (
            "Space toggles playback on media",
            "space",
            NONE,
            false,
            base_media(),
            Some(KeyAction::Command {
                command: ViewerCommand::TogglePlayback,
                reveal_list: false,
            }),
        ),
        (
            "Space held is ignored on media",
            "space",
            NONE,
            true,
            base_media(),
            None,
        ),
        (
            "Space ignored on image",
            "space",
            NONE,
            false,
            base_image(DisplayMode::Single),
            None,
        ),
        (
            "Space ignored on list",
            "space",
            NONE,
            false,
            base_list(),
            None,
        ),
        (
            "Space ignored while picking",
            "space",
            NONE,
            false,
            KeyContext {
                picking: true,
                ..base_media()
            },
            None,
        ),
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
            "Ctrl+T without Shift is ignored",
            "t",
            CTRL,
            false,
            base_list(),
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
        // Alt navigation & Backspace
        (
            "Alt+Left navigates Back",
            "left",
            ALT,
            false,
            base_list(),
            Some(KeyAction::Command {
                command: ViewerCommand::Navigate(Step::Back),
                reveal_list: false,
            }),
        ),
        (
            "Alt+Right navigates Forward",
            "right",
            ALT,
            false,
            base_list(),
            Some(KeyAction::Command {
                command: ViewerCommand::Navigate(Step::Forward),
                reveal_list: false,
            }),
        ),
        (
            "Alt+Up navigates Up",
            "up",
            ALT,
            false,
            base_list(),
            Some(KeyAction::Command {
                command: ViewerCommand::Navigate(Step::Up),
                reveal_list: false,
            }),
        ),
        (
            "Backspace navigates Up",
            "backspace",
            NONE,
            false,
            base_list(),
            Some(KeyAction::Command {
                command: ViewerCommand::Navigate(Step::Up),
                reveal_list: false,
            }),
        ),
        (
            "Shift+Backspace is ignored",
            "backspace",
            SHIFT,
            false,
            base_list(),
            None,
        ),
        // F5 refresh
        (
            "F5 refreshes folder",
            "f5",
            NONE,
            false,
            base_list(),
            Some(KeyAction::Command {
                command: ViewerCommand::RefreshFolder,
                reveal_list: false,
            }),
        ),
        (
            "F5 ignored while picking",
            "f5",
            NONE,
            false,
            KeyContext {
                picking: true,
                ..base_list()
            },
            None,
        ),
        // List arrows & Enter
        (
            "Enter opens selected item on list",
            "enter",
            NONE,
            false,
            base_list(),
            Some(KeyAction::Command {
                command: ViewerCommand::OpenItem(4),
                reveal_list: false,
            }),
        ),
        (
            "Enter defaults to item 0 when list_selection is None",
            "enter",
            NONE,
            false,
            KeyContext {
                list_selection: None,
                ..base_list()
            },
            Some(KeyAction::Command {
                command: ViewerCommand::OpenItem(0),
                reveal_list: false,
            }),
        ),
        (
            "Enter ignored while viewing",
            "enter",
            NONE,
            false,
            base_image(DisplayMode::Single),
            None,
        ),
        (
            "List Right moves Next and reveals selection (not reversed even in ToLeft)",
            "right",
            NONE,
            false,
            KeyContext {
                display_mode: DisplayMode::ToLeft,
                ..base_list()
            },
            Some(KeyAction::Command {
                command: ViewerCommand::Next,
                reveal_list: true,
            }),
        ),
        (
            "List Left moves Previous and reveals selection (not reversed even in ToLeft)",
            "left",
            NONE,
            false,
            KeyContext {
                display_mode: DisplayMode::ToLeft,
                ..base_list()
            },
            Some(KeyAction::Command {
                command: ViewerCommand::Previous,
                reveal_list: true,
            }),
        ),
        (
            "List Up moves -columns and reveals selection",
            "up",
            NONE,
            false,
            base_list(),
            Some(KeyAction::Command {
                command: ViewerCommand::MoveSelection(-5),
                reveal_list: true,
            }),
        ),
        (
            "List Down moves +columns and reveals selection",
            "down",
            NONE,
            false,
            base_list(),
            Some(KeyAction::Command {
                command: ViewerCommand::MoveSelection(5),
                reveal_list: true,
            }),
        ),
        // Image viewing arrows (Single / ToRight vs ToLeft reversal) & mode digits 1/2/3
        (
            "Image Single: Right -> Next",
            "right",
            NONE,
            false,
            base_image(DisplayMode::Single),
            Some(KeyAction::Command {
                command: ViewerCommand::Next,
                reveal_list: false,
            }),
        ),
        (
            "Image Single: Left -> Previous",
            "left",
            NONE,
            false,
            base_image(DisplayMode::Single),
            Some(KeyAction::Command {
                command: ViewerCommand::Previous,
                reveal_list: false,
            }),
        ),
        (
            "Image ToRight: Right -> Next, Left -> Previous",
            "right",
            NONE,
            false,
            base_image(DisplayMode::ToRight),
            Some(KeyAction::Command {
                command: ViewerCommand::Next,
                reveal_list: false,
            }),
        ),
        (
            "Image ToLeft reverses Left -> Next",
            "left",
            NONE,
            false,
            base_image(DisplayMode::ToLeft),
            Some(KeyAction::Command {
                command: ViewerCommand::Next,
                reveal_list: false,
            }),
        ),
        (
            "Image ToLeft reverses Right -> Previous",
            "right",
            NONE,
            false,
            base_image(DisplayMode::ToLeft),
            Some(KeyAction::Command {
                command: ViewerCommand::Previous,
                reveal_list: false,
            }),
        ),
        (
            "Image Up/Down ignored",
            "up",
            NONE,
            false,
            base_image(DisplayMode::Single),
            None,
        ),
        (
            "Image 1 -> Single",
            "1",
            NONE,
            false,
            base_image(DisplayMode::ToLeft),
            Some(KeyAction::Command {
                command: ViewerCommand::SetDisplayMode(DisplayMode::Single),
                reveal_list: false,
            }),
        ),
        (
            "Image 2 -> ToLeft",
            "2",
            NONE,
            false,
            base_image(DisplayMode::Single),
            Some(KeyAction::Command {
                command: ViewerCommand::SetDisplayMode(DisplayMode::ToLeft),
                reveal_list: false,
            }),
        ),
        (
            "Image 3 -> ToRight",
            "3",
            NONE,
            false,
            base_image(DisplayMode::Single),
            Some(KeyAction::Command {
                command: ViewerCommand::SetDisplayMode(DisplayMode::ToRight),
                reveal_list: false,
            }),
        ),
        ("List ignores 1/2/3", "1", NONE, false, base_list(), None),
        // Media viewing handles Left/Right (seek), Up/Down (volume), M (mute), ignores 1/2/3
        (
            "Media Left seeks -10s",
            "left",
            NONE,
            false,
            base_media(),
            Some(KeyAction::Command {
                command: ViewerCommand::SeekMediaBy(-10.0),
                reveal_list: false,
            }),
        ),
        (
            "Media Right seeks +10s",
            "right",
            NONE,
            false,
            base_media(),
            Some(KeyAction::Command {
                command: ViewerCommand::SeekMediaBy(10.0),
                reveal_list: false,
            }),
        ),
        (
            "Media Up increases volume",
            "up",
            NONE,
            false,
            base_media(),
            Some(KeyAction::Command {
                command: ViewerCommand::StepVolume(0.05),
                reveal_list: false,
            }),
        ),
        (
            "Media Down decreases volume",
            "down",
            NONE,
            false,
            base_media(),
            Some(KeyAction::Command {
                command: ViewerCommand::StepVolume(-0.05),
                reveal_list: false,
            }),
        ),
        (
            "Media M toggles mute",
            "m",
            NONE,
            false,
            base_media(),
            Some(KeyAction::Command {
                command: ViewerCommand::ToggleMute,
                reveal_list: false,
            }),
        ),
        ("Media ignores 1/2/3", "2", NONE, false, base_media(), None),
        // Unbound keys (Home/End/PageUp/PageDown are currently unbound in Favum)
        (
            "Unbound keys return None",
            "pagedown",
            NONE,
            false,
            base_image(DisplayMode::Single),
            None,
        ),
    ];

    for (case, key, mods, is_held, ctx, expected) in cases {
        let actual = resolve_key(key, *mods, *is_held, ctx.clone());
        assert_eq!(&actual, expected, "{case}");
    }
}
