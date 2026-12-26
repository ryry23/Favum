use super::theme;
use gpui::{prelude::*, *};

pub(super) fn small_glyph_icon(glyph: &'static str, size: f32) -> Div {
    div()
        .flex_none()
        .font_family(theme::FONT_ICON)
        .text_size(px(size))
        .text_color(rgb(theme::text_icon()))
        .child(glyph)
}

pub(super) fn media_icon() -> Div {
    let ink = rgb(theme::text_icon());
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

pub(super) fn executable_icon() -> Div {
    let ink = rgb(theme::text_icon());
    div()
        .relative()
        .flex_none()
        .w(px(48.))
        .h(px(42.))
        .border_1()
        .border_color(ink)
        .rounded(px(theme::RADIUS_SM))
        .child(div().w_full().h(px(10.)).border_b_1().border_color(ink))
        .child(
            div()
                .w_full()
                .h(px(30.))
                .flex()
                .items_center()
                .justify_center()
                .text_xs()
                .text_color(ink)
                .child("EXE"),
        )
}

pub(super) fn document_icon() -> Div {
    let ink = rgb(theme::text_icon());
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
                .bg(rgb(theme::bg_nav_opened()))
                .border_color(ink),
        )
}

pub(super) fn folder_icon(large: bool, selected: bool) -> Div {
    let ink = rgb(if selected || large {
        theme::sand()
    } else {
        theme::text_icon()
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
                .bg(rgb(theme::bg_nav_divider())),
        )
}

pub(super) fn bookmark_icon(filled: bool, color: u32) -> Div {
    let color = rgb(color);
    div().flex_none().w(px(14.)).h(px(16.)).child(
        canvas(
            |_, _, _| (),
            move |bounds, (), window, _| {
                let left = bounds.left() + px(1.5);
                let right = bounds.right() - px(1.5);
                let top = bounds.top() + px(1.);
                let bottom = bounds.bottom() - px(1.);
                let mid_x = (left + right) / 2.;
                let notch_y = bottom - px(4.);
                let mut builder = if filled {
                    PathBuilder::fill()
                } else {
                    PathBuilder::stroke(px(1.4))
                };
                builder.move_to(point(left, top));
                builder.line_to(point(right, top));
                builder.line_to(point(right, bottom));
                builder.line_to(point(mid_x, notch_y));
                builder.line_to(point(left, bottom));
                builder.close();
                if let Ok(path) = builder.build() {
                    window.paint_path(path, color);
                }
            },
        )
        .size_full(),
    )
}

/// Crosshair target icon for "reveal current folder" (16×16).
pub(super) fn reveal_icon(color: u32) -> Div {
    let ink = rgb(color);
    div()
        .relative()
        .flex_none()
        .size(px(16.))
        .flex()
        .items_center()
        .justify_center()
        .child(
            div()
                .size(px(10.))
                .rounded_full()
                .border(px(1.4))
                .border_color(ink)
                .flex()
                .items_center()
                .justify_center()
                .child(div().size(px(3.)).rounded_full().bg(ink)),
        )
        .child(
            div()
                .absolute()
                .top(px(0.5))
                .left(px(7.3))
                .w(px(1.4))
                .h(px(3.))
                .rounded_full()
                .bg(ink),
        )
        .child(
            div()
                .absolute()
                .bottom(px(0.5))
                .left(px(7.3))
                .w(px(1.4))
                .h(px(3.))
                .rounded_full()
                .bg(ink),
        )
        .child(
            div()
                .absolute()
                .left(px(0.5))
                .top(px(7.3))
                .w(px(3.))
                .h(px(1.4))
                .rounded_full()
                .bg(ink),
        )
        .child(
            div()
                .absolute()
                .right(px(0.5))
                .top(px(7.3))
                .w(px(3.))
                .h(px(1.4))
                .rounded_full()
                .bg(ink),
        )
}

/// Inward vertical chevrons icon for "collapse all folders" (16×16).
pub(super) fn collapse_all_icon(color: u32) -> Div {
    let ink = rgb(color);
    div().flex_none().size(px(16.)).child(
        canvas(
            |_, _, _| (),
            move |bounds, (), window, _| {
                let mut builder = PathBuilder::stroke(px(1.5));
                let l = bounds.left() + px(4.5);
                let m = bounds.left() + px(8.);
                let r = bounds.left() + px(11.5);
                let top = bounds.top();
                builder.move_to(point(l, top + px(2.5)));
                builder.line_to(point(m, top + px(6.)));
                builder.line_to(point(r, top + px(2.5)));
                builder.move_to(point(l, top + px(13.5)));
                builder.line_to(point(m, top + px(10.)));
                builder.line_to(point(r, top + px(13.5)));
                if let Ok(path) = builder.build() {
                    window.paint_path(path, ink);
                }
            },
        )
        .size_full(),
    )
}

/// Sidebar panel toggle icon with directional chevron (16×16).
pub(super) fn sidebar_toggle_icon(collapse: bool, color: u32) -> Div {
    let ink = rgb(color);
    div()
        .relative()
        .flex_none()
        .size(px(16.))
        .flex()
        .items_center()
        .justify_center()
        .child(
            div()
                .relative()
                .w(px(13.))
                .h(px(11.5))
                .rounded(px(2.))
                .border(px(1.4))
                .border_color(ink)
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .bottom_0()
                        .left(px(3.5))
                        .w(px(1.3))
                        .bg(ink),
                )
                .child(
                    canvas(
                        |_, _, _| (),
                        move |bounds, (), window, _| {
                            let mut builder = PathBuilder::stroke(px(1.3));
                            let cy = bounds.top() + px(4.35);
                            if collapse {
                                builder.move_to(point(bounds.left() + px(8.8), cy - px(2.)));
                                builder.line_to(point(bounds.left() + px(6.8), cy));
                                builder.line_to(point(bounds.left() + px(8.8), cy + px(2.)));
                            } else {
                                builder.move_to(point(bounds.left() + px(6.8), cy - px(2.)));
                                builder.line_to(point(bounds.left() + px(8.8), cy));
                                builder.line_to(point(bounds.left() + px(6.8), cy + px(2.)));
                            }
                            if let Ok(path) = builder.build() {
                                window.paint_path(path, ink);
                            }
                        },
                    )
                    .size_full(),
                ),
        )
}
