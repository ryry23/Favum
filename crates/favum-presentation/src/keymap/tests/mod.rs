use super::*;

mod media_and_guards;
mod navigation;
mod tabs_and_window;

pub(super) type KeyCase<'a> = (
    &'a str,
    &'a str,
    KeyMods,
    bool,
    KeyContext<'static>,
    Option<KeyAction>,
);

pub(super) fn assert_cases(cases: &[KeyCase<'_>]) {
    for (name, key, mods, held, ctx, expected) in cases {
        let actual = resolve_key(key, *mods, *held, ctx.clone());
        assert_eq!(&actual, expected, "{name}");
    }
}

fn base_list() -> KeyContext<'static> {
    KeyContext {
        viewing: false,
        viewing_media: false,
        fullscreen: false,
        menu_open: false,
        has_error: false,
        picking: false,
        is_home: false,
        current_folder: Some(std::path::Path::new("root/sub")),
        display_mode: DisplayMode::Single,
        spread_cover: true,
        tab_count: 3,
        active_index: 1,
        list_selection: Some(4),
        list_columns: 5,
        list_page_rows: 3,
        item_count: 50,
        view_count: 100,
    }
}

fn base_image(mode: DisplayMode) -> KeyContext<'static> {
    KeyContext {
        viewing: true,
        viewing_media: false,
        display_mode: mode,
        ..base_list()
    }
}

fn base_media() -> KeyContext<'static> {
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
