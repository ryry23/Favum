use super::image_pane;
use gpui::{KeyBinding, actions};
use pixhive_application::{settings::THUMBNAIL_EDGE, viewing::ViewerCommand};
use pixhive_domain::{navigation::Step, viewing::DisplayMode};

actions!(
    pixhive,
    [
        Escape,
        ToggleFullscreen,
        TogglePlayback,
        ToggleMute,
        CloseTab,
        NextTab,
        PreviousTab,
        StepThumbnailsUp,
        StepThumbnailsDown,
        ResetThumbnailEdge,
        NavigateBack,
        NavigateForward,
        NavigateUp,
        RefreshFolder,
        PickFolder,
        OpenSelectedItem,
        MoveLeft,
        MoveRight,
        MoveUp,
        MoveDown,
        SetDisplaySingle,
        SetDisplayToLeft,
        SetDisplayToRight,
    ]
);

pub fn key_bindings() -> Vec<KeyBinding> {
    vec![
        KeyBinding::new("escape", Escape, Some("Viewer")),
        KeyBinding::new("space", TogglePlayback, Some("Media")),
        KeyBinding::new("m", ToggleMute, Some("Media")),
        KeyBinding::new("f", ToggleFullscreen, Some("Viewing")),
        KeyBinding::new("ctrl-w", CloseTab, Some("Viewer")),
        KeyBinding::new("ctrl-tab", NextTab, Some("Viewer")),
        KeyBinding::new("ctrl-shift-tab", PreviousTab, Some("Viewer")),
        KeyBinding::new("ctrl-=", StepThumbnailsUp, Some("List")),
        KeyBinding::new("ctrl-+", StepThumbnailsUp, Some("List")),
        KeyBinding::new("ctrl--", StepThumbnailsDown, Some("List")),
        KeyBinding::new("ctrl-0", ResetThumbnailEdge, Some("List")),
        KeyBinding::new("ctrl-o", PickFolder, Some("Viewer")),
        KeyBinding::new("alt-left", NavigateBack, Some("Viewer")),
        KeyBinding::new("alt-right", NavigateForward, Some("Viewer")),
        KeyBinding::new("alt-up", NavigateUp, Some("Viewer")),
        KeyBinding::new("backspace", NavigateUp, Some("Viewer")),
        KeyBinding::new("f5", RefreshFolder, Some("Viewer")),
        KeyBinding::new("enter", OpenSelectedItem, Some("List")),
        KeyBinding::new("left", MoveLeft, Some("Viewer")),
        KeyBinding::new("right", MoveRight, Some("Viewer")),
        KeyBinding::new("up", MoveUp, Some("List")),
        KeyBinding::new("down", MoveDown, Some("List")),
        KeyBinding::new("1", SetDisplaySingle, Some("Viewing")),
        KeyBinding::new("2", SetDisplayToLeft, Some("Viewing")),
        KeyBinding::new("3", SetDisplayToRight, Some("Viewing")),
    ]
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct KeyMods {
    pub control: bool,
    pub alt: bool,
    pub shift: bool,
    pub platform: bool,
    pub function: bool,
}

impl KeyMods {
    pub(super) fn is_none(self) -> bool {
        !self.control && !self.alt && !self.shift && !self.platform && !self.function
    }
    pub(super) fn control_only(self) -> bool {
        self.control && !self.alt && !self.shift && !self.platform && !self.function
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct KeyContext {
    pub viewing: bool,
    pub viewing_media: bool,
    pub fullscreen: bool,
    pub menu_open: bool,
    pub picking: bool,
    pub display_mode: DisplayMode,
    pub tab_count: usize,
    pub active_index: usize,
    pub list_selection: Option<usize>,
    pub list_columns: usize,
}

#[derive(Debug, PartialEq)]
pub(super) enum KeyAction {
    Escape,
    ToggleFullscreen,
    StepThumbnails(i32),
    ApplyThumbnailEdge(u32),
    Command {
        command: ViewerCommand,
        reveal_list: bool,
    },
    RevealListOnly,
}

pub(super) fn resolve_key(
    key: &str,
    mods: KeyMods,
    is_held: bool,
    ctx: KeyContext,
) -> Option<KeyAction> {
    if key == "escape" {
        return Some(KeyAction::Escape);
    }
    if ctx.menu_open {
        return None;
    }
    if key == "space" && ctx.viewing && ctx.viewing_media && mods.is_none() && !ctx.picking {
        return (!is_held).then_some(KeyAction::Command {
            command: ViewerCommand::TogglePlayback,
            reveal_list: false,
        });
    }
    if key == "m" && ctx.viewing && ctx.viewing_media && mods.is_none() && !ctx.picking {
        return (!is_held).then_some(KeyAction::Command {
            command: ViewerCommand::ToggleMute,
            reveal_list: false,
        });
    }
    if key == "f" && ctx.viewing && mods.is_none() && !ctx.picking {
        return (!is_held).then_some(KeyAction::ToggleFullscreen);
    }
    if ctx.fullscreen && (!mods.is_none() || key == "backspace") {
        return None;
    }
    if mods.control && ctx.tab_count > 0 {
        let i = ctx.active_index;
        let n = ctx.tab_count;
        match key {
            "w" => {
                return Some(KeyAction::Command {
                    command: ViewerCommand::CloseTab(i),
                    reveal_list: false,
                });
            }
            "=" | "+" if !ctx.viewing && mods.control_only() => {
                return Some(KeyAction::StepThumbnails(1));
            }
            "-" if !ctx.viewing && mods.control_only() => {
                return Some(KeyAction::StepThumbnails(-1));
            }
            "0" if !ctx.viewing && mods.control_only() => {
                return Some(KeyAction::ApplyThumbnailEdge(THUMBNAIL_EDGE));
            }
            "tab" => {
                let target = if mods.shift {
                    (i + n - 1) % n
                } else {
                    (i + 1) % n
                };
                return Some(KeyAction::Command {
                    command: ViewerCommand::SelectTab(target),
                    reveal_list: false,
                });
            }
            _ => {}
        }
    }
    if mods.alt || key == "backspace" {
        let step = match key {
            "left" if mods.alt => Some(Step::Back),
            "right" if mods.alt => Some(Step::Forward),
            "up" if mods.alt => Some(Step::Up),
            "backspace" if mods.is_none() => Some(Step::Up),
            _ => None,
        };
        return step.map(|step| KeyAction::Command {
            command: ViewerCommand::Navigate(step),
            reveal_list: false,
        });
    }
    if key == "f5" && !ctx.fullscreen && !ctx.picking {
        return Some(KeyAction::Command {
            command: ViewerCommand::RefreshFolder,
            reveal_list: false,
        });
    }
    let command = match key {
        "o" if mods.control => Some(ViewerCommand::PickFolder),
        "enter" if !ctx.viewing => Some(ViewerCommand::OpenItem(ctx.list_selection.unwrap_or(0))),
        "left" if ctx.viewing && ctx.viewing_media => Some(ViewerCommand::SeekMediaBy(-10.0)),
        "right" if ctx.viewing && ctx.viewing_media => Some(ViewerCommand::SeekMediaBy(10.0)),
        "up" if ctx.viewing && ctx.viewing_media => Some(ViewerCommand::StepVolume(0.05)),
        "down" if ctx.viewing && ctx.viewing_media => Some(ViewerCommand::StepVolume(-0.05)),
        "left" | "right" if ctx.viewing && !ctx.viewing_media => Some(
            image_pane::horizontal_command(key, ctx.display_mode == DisplayMode::ToLeft),
        ),
        "right" if !ctx.viewing_media => Some(ViewerCommand::Next),
        "left" if !ctx.viewing_media => Some(ViewerCommand::Previous),
        "up" if !ctx.viewing => Some(ViewerCommand::MoveSelection(-(ctx.list_columns as isize))),
        "down" if !ctx.viewing => Some(ViewerCommand::MoveSelection(ctx.list_columns as isize)),
        "1" if ctx.viewing && !ctx.viewing_media => {
            Some(ViewerCommand::SetDisplayMode(DisplayMode::Single))
        }
        "2" if ctx.viewing && !ctx.viewing_media => {
            Some(ViewerCommand::SetDisplayMode(DisplayMode::ToLeft))
        }
        "3" if ctx.viewing && !ctx.viewing_media => {
            Some(ViewerCommand::SetDisplayMode(DisplayMode::ToRight))
        }
        _ => None,
    };
    let reveal_list = !ctx.viewing && matches!(key, "left" | "right" | "up" | "down");
    match (command, reveal_list) {
        (Some(command), reveal) => Some(KeyAction::Command {
            command,
            reveal_list: reveal,
        }),
        (None, true) => Some(KeyAction::RevealListOnly),
        (None, false) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base_list() -> KeyContext {
        KeyContext {
            viewing: false,
            viewing_media: false,
            fullscreen: false,
            menu_open: false,
            picking: false,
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
            // Escape works in every state, even when menu is open or fullscreen
            (
                "Escape on list",
                "escape",
                NONE,
                false,
                base_list(),
                Some(KeyAction::Escape),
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
            // Unbound keys (Home/End/PageUp/PageDown are currently unbound in PixHive)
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
            let actual = resolve_key(key, *mods, *is_held, *ctx);
            assert_eq!(&actual, expected, "{case}");
        }
    }
}
