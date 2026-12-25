use super::*;

mod media_and_guards;
mod navigation;
mod tabs_and_window;

pub(super) type KeyCase<'a> = (
    &'a str,
    &'a str,
    KeyMods,
    bool,
    KeyContext,
    Option<KeyAction>,
);

pub(super) fn assert_cases(cases: &[KeyCase<'_>]) {
    for (name, key, mods, held, ctx, expected) in cases {
        let actual = resolve_key(key, *mods, *held, ctx.clone());
        assert_eq!(&actual, expected, "{name}");
    }
}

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
