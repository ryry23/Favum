use super::*;

#[test]
fn alt_backspace_and_refresh_keys() {
    let cases: &[KeyCase<'_>] = &[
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
    ];
    assert_cases(cases);
}

#[test]
fn list_arrow_and_enter_keys() {
    let cases: &[KeyCase<'_>] = &[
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
    ];
    assert_cases(cases);
}

#[test]
fn image_viewing_arrow_and_mode_keys() {
    let cases: &[KeyCase<'_>] = &[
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
    ];
    assert_cases(cases);
}
