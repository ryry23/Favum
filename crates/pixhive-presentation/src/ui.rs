use crate::{nav_item, theme};
use gpui::{prelude::*, *};

/// Shared surface for floating panels (menus, popups, previews).
pub(super) fn popup() -> Div {
    div()
        .bg(rgb(theme::BG_POPUP))
        .border_1()
        .border_color(rgb(theme::BORDER_POPUP))
        .rounded(px(theme::RADIUS_UI))
}

/// Shared surface for hover tooltips.
pub(super) fn tooltip() -> Div {
    div()
        .bg(rgb(theme::BG_POPUP))
        .border_1()
        .border_color(rgb(theme::BORDER_POPUP))
        .rounded(px(theme::RADIUS_SM))
        .text_size(px(theme::TEXT_SIZE_SM))
        .text_color(rgb(theme::TEXT_PRIMARY))
}

/// 1px horizontal divider using the shared rule color.
pub(super) fn h_divider() -> Div {
    div().h(px(1.)).bg(rgb(theme::RULE))
}

/// Small rounded icon button frame shared across action bars and breadcrumbs.
pub(super) fn small_icon_button(id: impl Into<ElementId>, w: f32, h: f32) -> Stateful<Div> {
    div()
        .id(id)
        .w(px(w))
        .h(px(h))
        .rounded(px(theme::RADIUS_SM))
        .flex()
        .items_center()
        .justify_center()
}

/// Outer row container that keeps horizontal inset around a sidebar navigation pill.
pub(super) fn nav_pill_frame(height: f32) -> Div {
    div()
        .relative()
        .flex_none()
        .h(px(height))
        .w_full()
        .px(px(theme::NAV_PILL_INSET_X))
        .bg(rgb(theme::BG_NAV_OPENED))
        .flex()
        .items_center()
}

/// Rounded pill background for a sidebar navigation row.
pub(super) fn nav_pill(id: impl Into<ElementId>, selected: bool) -> Stateful<Div> {
    div()
        .id(id)
        .relative()
        .flex_1()
        .h_full()
        .flex()
        .items_center()
        .rounded(px(theme::RADIUS_CARD))
        .text_size(px(theme::TEXT_SIZE_NAV))
        .bg(rgb(nav_item::nav_bg(selected)))
        .hover(|s| {
            if selected {
                s
            } else {
                s.bg(rgb(theme::BG_ACTIVE))
            }
        })
}

/// Shared expand/collapse indicator for sidebar and tree rows.
pub(super) fn nav_toggle_button(
    id: impl Into<ElementId>,
    pending: bool,
    known_empty: bool,
    open: bool,
    on_toggle: impl Fn(&mut Window, &mut App) + 'static,
) -> AnyElement {
    if pending {
        return div()
            .w(px(theme::TOGGLE_W))
            .flex()
            .justify_center()
            .child("…")
            .into_any_element();
    }
    if known_empty {
        return div().w(px(theme::TOGGLE_W)).into_any_element();
    }
    div()
        .id(id)
        .w(px(theme::TOGGLE_W))
        .h_full()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(theme::RADIUS_SM))
        .text_color(rgb(theme::TEXT_SUBTLE))
        .hover(|s| {
            s.bg(rgb(theme::BG_ICON_HOVER))
                .text_color(rgb(theme::TEXT_PRIMARY))
        })
        .cursor_pointer()
        .child(if open { "▾" } else { "▸" })
        .on_click(move |_, window, cx| {
            on_toggle(window, cx);
        })
        .into_any_element()
}
