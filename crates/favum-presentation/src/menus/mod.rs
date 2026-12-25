mod submenus;
mod target_menus;
use submenus::{
    DisplayModeMenuProps, display_mode_submenu, recent_submenu, shortcut_hint, show_licenses_item,
};
use target_menus::target_menu;
mod parts;
mod target;
#[cfg(test)]
mod tests;

use super::*;
use parts::{RECENT_MENU, panel, panel_width, separator, sibling_item, submenu};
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
        None if popup.main_menu => 180.,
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
        let sidebar_label = if service.view_model().sidebar_visible() {
            text::SIDEBAR_HIDE
        } else {
            text::SIDEBAR_SHOW
        };
        menu = menu.child(
            sibling_item("toggle-sidebar", sidebar_label, cx)
                .child(shortcut_hint("Ctrl+B"))
                .on_click(cx.listener(|v, _, _, cx| v.command(ViewerCommand::ToggleSidebar, cx))),
        );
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
