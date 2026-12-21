use super::theme;
use gpui::{prelude::*, *};

pub(super) fn glyph(icon: &'static str, size: f32) -> Div {
    div()
        .font_family("Segoe MDL2 Assets")
        .text_size(px(size))
        .child(icon)
}

pub(super) fn media_icon() -> Div {
    let ink = rgb(theme::TEXT_ICON);
    div()
        .relative()
        .flex_none()
        .w(px(52.))
        .h(px(40.))
        .child(
            div()
                .absolute()
                .top(px(4.))
                .left(px(2.))
                .w(px(48.))
                .h(px(32.))
                .border_1()
                .border_color(ink),
        )
        .child(
            div()
                .absolute()
                .top(px(14.))
                .left(px(20.))
                .w(px(12.))
                .h(px(12.))
                .border_1()
                .border_color(ink),
        )
}

pub(super) fn document_icon() -> Div {
    let ink = rgb(theme::TEXT_ICON);
    div()
        .relative()
        .flex_none()
        .w(px(42.))
        .h(px(52.))
        .child(
            div()
                .absolute()
                .top(px(4.))
                .left_0()
                .w(px(36.))
                .h(px(48.))
                .border_1()
                .border_color(ink),
        )
        .child(
            div()
                .absolute()
                .top_0()
                .left(px(6.))
                .w(px(36.))
                .h(px(48.))
                .border_1()
                .bg(rgb(theme::BG_NAV_OPENED))
                .border_color(ink),
        )
}

pub(super) fn folder_icon(large: bool, selected: bool) -> Div {
    let ink = rgb(if selected || large {
        theme::SAND
    } else {
        theme::TEXT_ICON
    });
    if !large {
        return div()
            .flex_none()
            .w(px(15.))
            .h(px(12.))
            .child(div().w(px(7.)).h(px(3.)).rounded_t(px(1.)).bg(ink))
            .child(div().w_full().h(px(9.)).rounded_b(px(1.)).bg(ink));
    }
    let (w, h, lip, stroke) = (54., 39., 7., 2.);
    div()
        .relative()
        .flex_none()
        .w(px(w))
        .h(px(h))
        .child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .w(px((w * 0.44_f32).round()))
                .h(px(lip))
                .border_t(px(stroke))
                .border_x(px(stroke))
                .rounded_t(px(stroke))
                .border_color(ink),
        )
        .child(
            div()
                .absolute()
                .top(px(lip))
                .left_0()
                .right_0()
                .bottom_0()
                .border(px(stroke))
                .rounded(px(stroke))
                .border_color(ink)
                .bg(rgb(theme::BG_NAV_DIVIDER)),
        )
}
