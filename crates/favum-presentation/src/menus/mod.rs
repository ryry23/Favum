mod parts;
mod target;
#[cfg(test)]
mod tests;

use super::*;
use parts::{
    RECENT_MENU, item, panel, panel_width, recent_row, separator, sibling_item, submenu,
    wrapped_path,
};
use std::path::PathBuf;
pub(crate) use target::{MenuTarget, Popup};

pub(super) fn popup(
    service: &ViewerService,
    submenu_open: bool,
    popup: &Popup,
    w: f32,
    h: f32,
    fullscreen: bool,
    cx: &mut Context<Viewer>,
) -> Div {
    let pos = popup.position;
    let viewing =
        !popup.main_menu && popup.target.is_none() && service.view_model().state().viewing;
    let reserve = match &popup.target {
        Some(target) => target.reserve_height(),
        None if popup.main_menu => 148.,
        None if viewing => 156.,
        None => 80.,
    };
    let width = if viewing {
        360.
    } else if popup.main_menu && submenu_open {
        180. + RECENT_MENU + 4.
    } else {
        182.
    };
    let x = f32::from(pos.x).min((w - width).max(0.));
    let y = f32::from(pos.y).min((h - reserve).max(0.));
    let overlay = div()
        .absolute()
        .inset_0()
        .text_sm()
        .on_mouse_down(
            MouseButton::Middle,
            cx.listener(|v, _, window, cx| {
                if v.service.view_model().state().viewing && !v.service.view_model().is_picking() {
                    cx.stop_propagation();
                    v.escape(window, cx);
                }
            }),
        )
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|v, _, _, cx| {
                v.menu = None;
                v.submenu_open = false;
                cx.stop_propagation();
                cx.notify();
            }),
        )
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(|v, _, _, cx| {
                v.menu = None;
                v.submenu_open = false;
                cx.stop_propagation();
                cx.notify();
            }),
        );
    if let Some(target) = popup.target.clone() {
        return overlay.child(target_menu(service, x, y, target, cx));
    }
    let menu_ctx = MainMenuContext {
        x,
        y,
        w,
        is_main: popup.main_menu,
        viewing,
        fullscreen,
        submenu_open,
    };
    main_menu(service, overlay, menu_ctx, cx)
}

fn target_menu(
    service: &ViewerService,
    x: f32,
    y: f32,
    target: MenuTarget,
    cx: &mut Context<Viewer>,
) -> Div {
    let menu = panel(x, y);
    match target {
        MenuTarget::Tab { index, path, file } => tab_menu(menu, index, path, file, cx),
        MenuTarget::Library(folder) => {
            let is_open = service.view_model().tree_open() == Some(&folder);
            let bookmarked = service.view_model().is_bookmarked(&folder);
            library_menu(menu, folder, is_open, bookmarked, cx)
        }
        MenuTarget::Bookmark(folder) => bookmark_menu(menu, folder, cx),
        MenuTarget::TreeFolder(folder) => {
            let bookmarked = service.view_model().is_bookmarked(&folder);
            tree_folder_menu(menu, folder, bookmarked, cx)
        }
        MenuTarget::ListFolder { index, path } => {
            let bookmarked = service.view_model().is_bookmarked(&path);
            list_folder_menu(menu, index, path, bookmarked, cx)
        }
        MenuTarget::ListFile { index, path } => list_file_menu(menu, index, path, cx),
        MenuTarget::ListExecutable { path } => list_executable_menu(menu, path, cx),
    }
}

fn cmd_item(
    id: &'static str,
    label: &'static str,
    command: impl Fn() -> ViewerCommand + 'static,
    cx: &mut Context<Viewer>,
) -> Stateful<Div> {
    item(id, label).on_click(cx.listener(move |v, _, _, cx| v.command(command(), cx)))
}

fn explorer_item(
    id: &'static str,
    label: &'static str,
    path: PathBuf,
    cx: &mut Context<Viewer>,
) -> Stateful<Div> {
    cmd_item(
        id,
        label,
        move || ViewerCommand::OpenInExplorer(path.clone()),
        cx,
    )
}

fn bookmark_toggle_item(
    id: &'static str,
    path: PathBuf,
    bookmarked: bool,
    cx: &mut Context<Viewer>,
) -> Stateful<Div> {
    let label = bookmark_toggle_label(bookmarked);
    cmd_item(
        id,
        label,
        move || ViewerCommand::ToggleBookmark(path.clone()),
        cx,
    )
}

fn tab_menu(
    mut menu: Div,
    index: usize,
    path: Option<PathBuf>,
    file: bool,
    cx: &mut Context<Viewer>,
) -> Div {
    menu = menu.child(cmd_item(
        "tab-close-menu",
        text::CLOSE,
        move || ViewerCommand::CloseTab(index),
        cx,
    ));
    if let Some(path) = path {
        let label = if file {
            text::REVEAL_IN_EXPLORER
        } else {
            text::OPEN_IN_EXPLORER
        };
        menu = menu.child(explorer_item("tab-explorer", label, path, cx));
    }
    menu
}

fn library_menu(
    mut menu: Div,
    folder: PathBuf,
    is_open: bool,
    bookmarked: bool,
    cx: &mut Context<Viewer>,
) -> Div {
    let (open_bg, reveal, bookmark, remove) =
        (folder.clone(), folder.clone(), folder.clone(), folder);
    if is_open {
        menu = menu.child(cmd_item(
            "collapse",
            text::COLLAPSE,
            || ViewerCommand::CollapseTree,
            cx,
        ));
    }
    menu.child(cmd_item(
        "library-new-tab",
        text::OPEN_IN_NEW_TAB,
        move || ViewerCommand::BackgroundLibrary(open_bg.clone()),
        cx,
    ))
    .child(explorer_item(
        "library-explorer",
        text::OPEN_IN_EXPLORER,
        reveal,
        cx,
    ))
    .child(bookmark_toggle_item(
        "library-bookmark",
        bookmark,
        bookmarked,
        cx,
    ))
    .child(separator())
    .child(cmd_item(
        "unlist",
        text::REMOVE_FROM_LIBRARY,
        move || ViewerCommand::RemoveLibrary(remove.clone()),
        cx,
    ))
}

fn bookmark_menu(menu: Div, folder: PathBuf, cx: &mut Context<Viewer>) -> Div {
    let (open_bg, reveal, remove) = (folder.clone(), folder.clone(), folder);
    menu.child(cmd_item(
        "bookmark-new-tab",
        text::OPEN_IN_NEW_TAB,
        move || ViewerCommand::BackgroundBookmark(open_bg.clone()),
        cx,
    ))
    .child(explorer_item(
        "bookmark-explorer",
        text::OPEN_IN_EXPLORER,
        reveal,
        cx,
    ))
    .child(cmd_item(
        "unbookmark",
        text::BOOKMARK_REMOVE,
        move || ViewerCommand::RemoveBookmark(remove.clone()),
        cx,
    ))
}

fn tree_folder_menu(menu: Div, folder: PathBuf, bookmarked: bool, cx: &mut Context<Viewer>) -> Div {
    let (open_bg, path) = (folder.clone(), folder.clone());
    menu.child(cmd_item(
        "tree-new-tab",
        text::OPEN_IN_NEW_TAB,
        move || ViewerCommand::BackgroundFolder(open_bg.clone()),
        cx,
    ))
    .child(bookmark_toggle_item(
        "bookmark-toggle",
        path,
        bookmarked,
        cx,
    ))
    .child(explorer_item(
        "explorer",
        text::OPEN_IN_EXPLORER,
        folder,
        cx,
    ))
}

fn list_folder_menu(
    menu: Div,
    index: usize,
    path: PathBuf,
    bookmarked: bool,
    cx: &mut Context<Viewer>,
) -> Div {
    let (reveal, bookmark) = (path.clone(), path);
    menu.child(cmd_item(
        "list-open",
        text::OPEN,
        move || ViewerCommand::OpenItem(index),
        cx,
    ))
    .child(cmd_item(
        "list-new-tab",
        text::OPEN_IN_NEW_TAB,
        move || ViewerCommand::BackgroundItem(index),
        cx,
    ))
    .child(explorer_item(
        "list-explorer",
        text::OPEN_IN_EXPLORER,
        reveal,
        cx,
    ))
    .child(bookmark_toggle_item(
        "list-bookmark",
        bookmark,
        bookmarked,
        cx,
    ))
}

fn list_executable_menu(menu: Div, path: PathBuf, cx: &mut Context<Viewer>) -> Div {
    let launch = path.clone();
    menu.child(cmd_item(
        "list-launch",
        text::LAUNCH,
        move || ViewerCommand::LaunchExecutable(launch.clone()),
        cx,
    ))
    .child(explorer_item(
        "list-explorer",
        text::REVEAL_IN_EXPLORER,
        path,
        cx,
    ))
}

fn list_file_menu(menu: Div, index: usize, path: PathBuf, cx: &mut Context<Viewer>) -> Div {
    menu.child(cmd_item(
        "list-open",
        text::OPEN,
        move || ViewerCommand::OpenItem(index),
        cx,
    ))
    .child(cmd_item(
        "list-new-tab",
        text::OPEN_IN_NEW_TAB,
        move || ViewerCommand::BackgroundItem(index),
        cx,
    ))
    .child(explorer_item(
        "list-explorer",
        text::REVEAL_IN_EXPLORER,
        path,
        cx,
    ))
}

fn bookmark_toggle_label(bookmarked: bool) -> &'static str {
    if bookmarked {
        text::BOOKMARK_REMOVE
    } else {
        text::BOOKMARK_ADD
    }
}

struct MainMenuContext {
    x: f32,
    y: f32,
    w: f32,
    is_main: bool,
    viewing: bool,
    fullscreen: bool,
    submenu_open: bool,
}

fn main_menu(
    service: &ViewerService,
    mut overlay: Div,
    ctx: MainMenuContext,
    cx: &mut Context<Viewer>,
) -> Div {
    let MainMenuContext {
        x,
        y,
        w,
        is_main,
        viewing,
        fullscreen,
        submenu_open,
    } = ctx;
    let mut menu = panel(x, y);
    if viewing {
        if service.view_model().media_path().is_none() {
            menu = menu.child(submenu(text::DISPLAY_MODE, cx));
        }
        if let Some(path) = service.view_model().viewing_path().cloned() {
            menu = menu.child(
                sibling_item("reveal", text::REVEAL_IN_EXPLORER, cx).on_click(cx.listener(
                    move |v, _, _, cx| v.command(ViewerCommand::OpenInExplorer(path.clone()), cx),
                )),
            );
        }
        if !fullscreen {
            menu = menu.child(
                sibling_item("fullscreen", text::FULLSCREEN, cx)
                    .child(shortcut_hint("F"))
                    .on_click(cx.listener(|v, _, window, cx| {
                        v.menu = None;
                        v.submenu_open = false;
                        v.toggle_fullscreen(window, cx);
                    })),
            );
        }
        if fullscreen || service.view_model().can_navigate(Step::Back) {
            let label = if fullscreen {
                text::EXIT_FULLSCREEN
            } else {
                text::BACK_TO_LIST
            };
            menu = menu.child(separator()).child(
                sibling_item("close", label, cx)
                    .child(shortcut_hint("Esc"))
                    .on_click(cx.listener(|v, _, window, cx| {
                        v.menu = None;
                        v.submenu_open = false;
                        v.escape(window, cx)
                    })),
            );
        }
    } else {
        let has_recent = service.view_model().recent().next().is_some();
        if has_recent {
            menu = panel_width(x, y, RECENT_MENU);
        }
        menu = menu.child(
            sibling_item("open", text::OPEN_FOLDER, cx)
                .child(shortcut_hint("Ctrl+O"))
                .on_click(cx.listener(|v, _, _, cx| v.command(ViewerCommand::PickFolder, cx))),
        );
        if has_recent {
            menu = menu.child(submenu(text::RECENT_FOLDERS, cx));
        }
    }
    let mut menu = menu.child(separator());
    if show_licenses_item(is_main) {
        menu = menu.child(
            sibling_item("licenses", text::LICENSES, cx).on_click(cx.listener(|v, _, _, cx| {
                v.menu = None;
                v.submenu_open = false;
                v.licenses_open = true;
                cx.notify();
            })),
        );
    }
    overlay = overlay.child(menu.child(
        sibling_item("quit", text::QUIT, cx).on_click(|_, window, _| window.remove_window()),
    ));
    if is_main && submenu_open {
        let recent: Vec<_> = service.view_model().recent().cloned().collect();
        if let Some(sub) = recent_submenu(recent, x, y, w, cx) {
            overlay = overlay.child(sub);
        }
    }
    if viewing && submenu_open {
        overlay = overlay.child(display_mode_submenu(
            DisplayModeMenuProps {
                current: service.view_model().display_mode(),
                spread_cover: service.view_model().spread_cover(),
                x,
                y,
                w,
            },
            cx,
        ));
    }
    overlay
}

fn recent_submenu(
    recent: Vec<PathBuf>,
    x: f32,
    y: f32,
    w: f32,
    cx: &mut Context<Viewer>,
) -> Option<Stateful<Div>> {
    if recent.is_empty() {
        return None;
    }
    let right = (w - (x + RECENT_MENU)).max(0.);
    let (left, sub_w) = if right >= 180. {
        (x + RECENT_MENU, right.min(640.))
    } else {
        let sub_w = x.clamp(180., 640.);
        ((x - sub_w).max(0.), sub_w)
    };
    let mut sub = panel_width(left, y + 36., sub_w)
        .id("recent-submenu")
        .max_h(px(360.))
        .overflow_y_scroll();
    for (index, path) in recent.into_iter().enumerate() {
        let open = path.clone();
        sub = sub.child(recent_row(("recent", index), wrapped_path(&path)).on_click(
            cx.listener(move |v, _, _, cx| v.command(ViewerCommand::OpenRecent(open.clone()), cx)),
        ));
    }
    Some(sub)
}

struct DisplayModeMenuProps {
    current: DisplayMode,
    spread_cover: bool,
    x: f32,
    y: f32,
    w: f32,
}

fn show_licenses_item(main_menu: bool) -> bool {
    main_menu
}

fn shortcut_hint(label: &'static str) -> Div {
    div()
        .pl_4()
        .text_xs()
        .text_color(rgb(theme::text_muted()))
        .child(label)
}

fn check_row(id: &'static str, mark: &'static str, label: &'static str) -> Stateful<Div> {
    item(id, "").child(
        div()
            .flex_1()
            .flex()
            .items_center()
            .child(
                div()
                    .w(px(18.))
                    .flex_none()
                    .text_color(rgb(theme::sand()))
                    .child(mark),
            )
            .child(label),
    )
}

fn display_mode_submenu(props: DisplayModeMenuProps, cx: &mut Context<Viewer>) -> Div {
    let DisplayModeMenuProps {
        current,
        spread_cover,
        x,
        y,
        w,
    } = props;
    let sub_w = 220.;
    let left = if x + 180. + sub_w <= w {
        x + 180.
    } else {
        (x - sub_w).max(0.)
    };
    let mut sub = panel_width(left, y, sub_w);
    for (id, label, mode) in [
        ("single", text::DISPLAY_SINGLE, DisplayMode::Single),
        ("to-left", text::DISPLAY_TO_LEFT, DisplayMode::ToLeft),
        ("to-right", text::DISPLAY_TO_RIGHT, DisplayMode::ToRight),
    ] {
        let mark = if current == mode { "●" } else { "○" };
        sub = sub.child(check_row(id, mark, label).on_click(
            cx.listener(move |v, _, _, cx| v.command(ViewerCommand::SetDisplayMode(mode), cx)),
        ));
    }
    let check = if spread_cover { "✓" } else { "" };
    sub = sub.child(separator()).child(
        check_row("spread-cover", check, text::SPREAD_COVER).on_click(cx.listener(
            move |v, _, _, cx| v.command(ViewerCommand::SetSpreadCover(!spread_cover), cx),
        )),
    );
    sub
}
