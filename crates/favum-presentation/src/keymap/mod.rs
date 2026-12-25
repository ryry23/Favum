use super::{home::HomeMove, image_pane};
use favum_application::{settings::THUMBNAIL_EDGE, viewing::ViewerCommand};
use favum_domain::{navigation::Step, viewing::DisplayMode};
use gpui::{KeyBinding, actions};

actions!(
    favum,
    [
        Escape,
        ToggleFullscreen,
        TogglePlayback,
        ToggleMute,
        ToggleSidebar,
        NewHomeTab,
        CloseTab,
        RestoreTab,
        NextTab,
        PreviousTab,
        SelectTab1,
        SelectTab2,
        SelectTab3,
        SelectTab4,
        SelectTab5,
        SelectTab6,
        SelectTab7,
        SelectTab8,
        SelectTab9,
        StepThumbnailsUp,
        StepThumbnailsDown,
        ResetThumbnailEdge,
        NavigateBack,
        NavigateForward,
        NavigateUp,
        RefreshFolder,
        PickFolder,
        ToggleBookmark,
        OpenSelectedItem,
        MoveLeft,
        MoveRight,
        MoveUp,
        MoveDown,
        MoveHome,
        MoveEnd,
        PageUp,
        PageDown,
        SetDisplaySingle,
        SetDisplayToLeft,
        SetDisplayToRight,
        ToggleSpreadCover,
    ]
);

pub fn key_bindings() -> Vec<KeyBinding> {
    vec![
        KeyBinding::new("escape", Escape, Some("Viewer")),
        KeyBinding::new("space", TogglePlayback, Some("Media")),
        KeyBinding::new("m", ToggleMute, Some("Media")),
        KeyBinding::new("f", ToggleFullscreen, Some("Viewing")),
        KeyBinding::new("ctrl-b", ToggleSidebar, Some("Viewer")),
        KeyBinding::new("ctrl-t", NewHomeTab, Some("Viewer")),
        KeyBinding::new("ctrl-w", CloseTab, Some("Viewer")),
        KeyBinding::new("ctrl-shift-t", RestoreTab, Some("Viewer")),
        KeyBinding::new("ctrl-tab", NextTab, Some("Viewer")),
        KeyBinding::new("ctrl-shift-tab", PreviousTab, Some("Viewer")),
        KeyBinding::new("ctrl-1", SelectTab1, Some("Viewer")),
        KeyBinding::new("ctrl-2", SelectTab2, Some("Viewer")),
        KeyBinding::new("ctrl-3", SelectTab3, Some("Viewer")),
        KeyBinding::new("ctrl-4", SelectTab4, Some("Viewer")),
        KeyBinding::new("ctrl-5", SelectTab5, Some("Viewer")),
        KeyBinding::new("ctrl-6", SelectTab6, Some("Viewer")),
        KeyBinding::new("ctrl-7", SelectTab7, Some("Viewer")),
        KeyBinding::new("ctrl-8", SelectTab8, Some("Viewer")),
        KeyBinding::new("ctrl-9", SelectTab9, Some("Viewer")),
        KeyBinding::new("ctrl-=", StepThumbnailsUp, Some("List")),
        KeyBinding::new("ctrl-+", StepThumbnailsUp, Some("List")),
        KeyBinding::new("ctrl--", StepThumbnailsDown, Some("List")),
        KeyBinding::new("ctrl-0", ResetThumbnailEdge, Some("List")),
        KeyBinding::new("ctrl-o", PickFolder, Some("Viewer")),
        KeyBinding::new("ctrl-d", ToggleBookmark, Some("List")),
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
        KeyBinding::new("home", MoveHome, Some("Viewer")),
        KeyBinding::new("end", MoveEnd, Some("Viewer")),
        KeyBinding::new("pageup", PageUp, Some("Viewer")),
        KeyBinding::new("pagedown", PageDown, Some("Viewer")),
        KeyBinding::new("1", SetDisplaySingle, Some("Viewing")),
        KeyBinding::new("2", SetDisplayToLeft, Some("Viewing")),
        KeyBinding::new("3", SetDisplayToRight, Some("Viewing")),
        KeyBinding::new("0", ToggleSpreadCover, Some("Viewing")),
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
    pub(super) fn control_shift_only(self) -> bool {
        self.control && self.shift && !self.alt && !self.platform && !self.function
    }
}

#[derive(Clone, Debug)]
pub(super) struct KeyContext<'a> {
    pub viewing: bool,
    pub viewing_media: bool,
    pub fullscreen: bool,
    pub menu_open: bool,
    pub has_error: bool,
    pub picking: bool,
    pub is_home: bool,
    pub current_folder: Option<&'a std::path::Path>,
    pub display_mode: DisplayMode,
    pub spread_cover: bool,
    pub tab_count: usize,
    pub active_index: usize,
    pub list_selection: Option<usize>,
    pub list_columns: usize,
    pub list_page_rows: usize,
    pub item_count: usize,
    pub view_count: usize,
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
    HomeMove(HomeMove),
    HomeOpen,
}

pub(super) fn resolve_key(
    key: &str,
    mods: KeyMods,
    is_held: bool,
    ctx: KeyContext,
) -> Option<KeyAction> {
    if key == "escape" {
        if ctx.menu_open || ctx.fullscreen || ctx.has_error || ctx.viewing {
            return Some(KeyAction::Escape);
        }
        if !is_held && mods.is_none() && !ctx.is_home && !ctx.picking {
            return Some(KeyAction::Command {
                command: ViewerCommand::Navigate(Step::Up),
                reveal_list: false,
            });
        }
        return None;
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
    if mods.control
        && ctx.tab_count > 0
        && let Some(action) = resolve_control_tab_key(key, mods, &ctx)
    {
        return Some(action);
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
    if key == "f5" && mods.is_none() && !ctx.fullscreen && !ctx.picking {
        return Some(KeyAction::Command {
            command: ViewerCommand::RefreshFolder,
            reveal_list: false,
        });
    }
    if ctx.is_home && !ctx.viewing && !ctx.fullscreen && !ctx.picking && mods.is_none() {
        let home_action = match key {
            "left" => Some(KeyAction::HomeMove(HomeMove::Left)),
            "right" => Some(KeyAction::HomeMove(HomeMove::Right)),
            "up" => Some(KeyAction::HomeMove(HomeMove::Up)),
            "down" => Some(KeyAction::HomeMove(HomeMove::Down)),
            "home" => Some(KeyAction::HomeMove(HomeMove::Home)),
            "end" => Some(KeyAction::HomeMove(HomeMove::End)),
            "pageup" => Some(KeyAction::HomeMove(HomeMove::PageUp)),
            "pagedown" => Some(KeyAction::HomeMove(HomeMove::PageDown)),
            "enter" => Some(KeyAction::HomeOpen),
            _ => None,
        };
        if home_action.is_some() {
            return home_action;
        }
    }
    let command = if mods.control_only() {
        match key {
            "o" => Some(ViewerCommand::PickFolder),
            "b" if !ctx.fullscreen && !ctx.picking => Some(ViewerCommand::ToggleSidebar),
            "d" if !ctx.is_home && !ctx.viewing && !ctx.fullscreen => ctx
                .current_folder
                .map(|p| ViewerCommand::ToggleBookmark(p.to_path_buf())),
            _ => None,
        }
    } else if mods.is_none() {
        plain_command(key, is_held, &ctx)
    } else {
        None
    };
    let reveal_list = !ctx.viewing
        && (matches!(key, "left" | "right" | "up" | "down")
            || (command.is_some() && matches!(key, "home" | "end" | "pageup" | "pagedown")));
    match (command, reveal_list) {
        (Some(command), reveal) => Some(KeyAction::Command {
            command,
            reveal_list: reveal,
        }),
        (None, true) => Some(KeyAction::RevealListOnly),
        (None, false) => None,
    }
}

fn resolve_control_tab_key(key: &str, mods: KeyMods, ctx: &KeyContext) -> Option<KeyAction> {
    let i = ctx.active_index;
    let n = ctx.tab_count;
    match key {
        "t" if mods.control_only() && !ctx.picking => Some(KeyAction::Command {
            command: ViewerCommand::NewHomeTab,
            reveal_list: false,
        }),
        "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9"
            if mods.control_only() && !ctx.picking =>
        {
            let target = if key == "9" {
                n - 1
            } else {
                (key.as_bytes()[0] - b'1') as usize
            };
            (target < n).then_some(KeyAction::Command {
                command: ViewerCommand::SelectTab(target),
                reveal_list: false,
            })
        }
        "w" if mods.control_only() => Some(KeyAction::Command {
            command: ViewerCommand::CloseTab(i),
            reveal_list: false,
        }),
        "t" if mods.control_shift_only() => Some(KeyAction::Command {
            command: ViewerCommand::RestoreTab,
            reveal_list: false,
        }),
        "=" | "+" if !ctx.is_home && !ctx.viewing && mods.control_only() => {
            Some(KeyAction::StepThumbnails(1))
        }
        "-" if !ctx.is_home && !ctx.viewing && mods.control_only() => {
            Some(KeyAction::StepThumbnails(-1))
        }
        "0" if !ctx.is_home && !ctx.viewing && mods.control_only() => {
            Some(KeyAction::ApplyThumbnailEdge(THUMBNAIL_EDGE))
        }
        "tab" if mods.control && !mods.alt && !mods.platform => {
            let target = if mods.shift {
                (i + n - 1) % n
            } else {
                (i + 1) % n
            };
            Some(KeyAction::Command {
                command: ViewerCommand::SelectTab(target),
                reveal_list: false,
            })
        }
        _ => None,
    }
}

fn plain_command(key: &str, is_held: bool, ctx: &KeyContext) -> Option<ViewerCommand> {
    if ctx.picking {
        return None;
    }
    match key {
        "enter" if !ctx.viewing => Some(ViewerCommand::OpenItem(ctx.list_selection.unwrap_or(0))),
        "left" if ctx.viewing && ctx.viewing_media => Some(ViewerCommand::SeekMediaBy(-10.0)),
        "right" if ctx.viewing && ctx.viewing_media => Some(ViewerCommand::SeekMediaBy(10.0)),
        "up" if ctx.viewing && ctx.viewing_media => Some(ViewerCommand::StepVolume(0.05)),
        "down" if ctx.viewing && ctx.viewing_media => Some(ViewerCommand::StepVolume(-0.05)),
        "left" | "right" if ctx.viewing && !ctx.viewing_media => Some(
            image_pane::horizontal_command(key, ctx.display_mode == DisplayMode::ToLeft),
        ),
        "home" if ctx.viewing && !ctx.viewing_media && ctx.view_count > 0 => {
            Some(ViewerCommand::Seek(0))
        }
        "end" if ctx.viewing && !ctx.viewing_media && ctx.view_count > 0 => {
            Some(ViewerCommand::Seek(ctx.view_count - 1))
        }
        "pageup" if ctx.viewing && !ctx.viewing_media => Some(ViewerCommand::Previous),
        "pagedown" if ctx.viewing && !ctx.viewing_media => Some(ViewerCommand::Next),
        "right" if !ctx.viewing_media => Some(ViewerCommand::Next),
        "left" if !ctx.viewing_media => Some(ViewerCommand::Previous),
        "up" if !ctx.viewing => Some(ViewerCommand::MoveSelection(-(ctx.list_columns as isize))),
        "down" if !ctx.viewing => Some(ViewerCommand::MoveSelection(ctx.list_columns as isize)),
        "home" if !ctx.viewing && !ctx.is_home && !ctx.fullscreen && ctx.item_count > 0 => {
            let cur = ctx.list_selection.unwrap_or(0);
            Some(ViewerCommand::MoveSelection(-(cur as isize)))
        }
        "end" if !ctx.viewing && !ctx.is_home && !ctx.fullscreen && ctx.item_count > 0 => {
            let cur = ctx.list_selection.unwrap_or(0);
            Some(ViewerCommand::MoveSelection(
                (ctx.item_count - 1) as isize - cur as isize,
            ))
        }
        "pageup" if !ctx.viewing && !ctx.is_home && !ctx.fullscreen && ctx.item_count > 0 => {
            let step = (ctx.list_page_rows.max(1) * ctx.list_columns.max(1)) as isize;
            Some(ViewerCommand::MoveSelection(-step))
        }
        "pagedown" if !ctx.viewing && !ctx.is_home && !ctx.fullscreen && ctx.item_count > 0 => {
            let step = (ctx.list_page_rows.max(1) * ctx.list_columns.max(1)) as isize;
            Some(ViewerCommand::MoveSelection(step))
        }
        "0" if !is_held
            && ctx.viewing
            && !ctx.viewing_media
            && ctx.display_mode != DisplayMode::Single =>
        {
            Some(ViewerCommand::SetSpreadCover(!ctx.spread_cover))
        }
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
    }
}

#[cfg(test)]
mod tests;
