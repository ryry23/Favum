use super::super::*;
use gpui::{prelude::*, *};

pub(super) const RECENT_MENU: f32 = 208.;

pub(super) fn submenu(label: &'static str, cx: &mut Context<Viewer>) -> Stateful<Div> {
    item("submenu", label)
        .child("▶")
        .on_hover(cx.listener(|v, over: &bool, _, cx| {
            if *over && !v.submenu_open {
                v.submenu_open = true;
                cx.notify();
            }
        }))
        .on_click(cx.listener(|v, _, _, cx| {
            v.submenu_open = true;
            cx.notify();
        }))
}

pub(super) fn separator() -> Div {
    div().h(px(1.)).bg(rgb(theme::BG_MENU_SEPARATOR))
}

pub(super) fn wrapped_path(path: &std::path::Path) -> String {
    let label = dunce::simplified(path)
        .to_string_lossy()
        .replace(['\\', '/'], std::path::MAIN_SEPARATOR_STR);
    label.replace(
        std::path::MAIN_SEPARATOR,
        &format!("{}\u{200b}", std::path::MAIN_SEPARATOR),
    )
}

pub(super) fn recent_row(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
) -> Stateful<Div> {
    div()
        .id(id)
        .min_h(px(32.))
        .px_2()
        .py_1()
        .flex()
        .items_center()
        .cursor_pointer()
        .whitespace_normal()
        .hover(|d| d.bg(rgb(theme::BG_NAV_ACTIVE)))
        .child(label.into())
}

pub(super) fn item(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Stateful<Div> {
    div()
        .id(id)
        .h(px(32.))
        .justify_between()
        .whitespace_nowrap()
        .px_2()
        .flex()
        .items_center()
        .cursor_pointer()
        .hover(|d| d.bg(rgb(theme::BG_NAV_ACTIVE)))
        .child(label.into())
}

pub(super) fn panel(x: f32, y: f32) -> Div {
    panel_width(x, y, 180.)
}

pub(super) fn panel_width(x: f32, y: f32, width: f32) -> Div {
    div()
        .absolute()
        .left(px(x))
        .top(px(y))
        .w(px(width))
        .p_1()
        .bg(rgb(theme::BG_MENU))
        .bg(rgb(theme::BG_MENU_SUB))
        .rounded_md()
        .text_size(px(13.))
        .border_1()
        .border_color(rgb(theme::BORDER_MENU))
        .occlude()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
}
