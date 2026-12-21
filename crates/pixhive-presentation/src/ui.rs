use crate::theme;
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
        .rounded(px(theme::RADIUS_CARD))
        .text_size(px(12.))
        .text_color(rgb(theme::TEXT_PRIMARY))
}

/// 1px horizontal divider using the shared rule color.
pub(super) fn h_divider() -> Div {
    div().h(px(1.)).bg(rgb(theme::RULE))
}
