use super::*;

#[test]
fn menu_and_space_keys() {
    let cases: &[KeyCase<'_>] = &[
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
    ];
    assert_cases(cases);
}

#[test]
fn media_and_unbound_keys() {
    let cases: &[KeyCase<'_>] = &[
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
    assert_cases(cases);
}
