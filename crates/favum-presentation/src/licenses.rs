use super::*;

const LICENSES_TEXT: &str = include_str!("../../../THIRD_PARTY_LICENSES.txt");

pub(super) fn modal(width: f32, height: f32, cx: &mut Context<Viewer>) -> Stateful<Div> {
    let dialog_w = (width - 64.).clamp(320., 760.);
    let dialog_h = (height - 80.).clamp(240., 560.);
    div()
        .id("licenses-overlay")
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .bg(rgba(theme::bg_footer_floating()))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|v, _, _, cx| {
                v.licenses_open = false;
                cx.stop_propagation();
                cx.notify();
            }),
        )
        .on_scroll(|_, _, cx| {
            cx.stop_propagation();
        })
        .child(
            div()
                .id("licenses-dialog")
                .w(px(dialog_w))
                .h(px(dialog_h))
                .flex()
                .flex_col()
                .rounded_md()
                .border_1()
                .border_color(rgb(theme::border_popup()))
                .bg(rgb(theme::bg_popup()))
                .on_mouse_down(MouseButton::Left, |_, _, cx| {
                    cx.stop_propagation();
                })
                .child(
                    div()
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_between()
                        .px_4()
                        .py_2()
                        .border_b_1()
                        .border_color(rgb(theme::border_popup()))
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(theme::text_white()))
                                .child(text::LICENSES),
                        )
                        .child(
                            div()
                                .id("licenses-close")
                                .px_2()
                                .py_1()
                                .rounded_sm()
                                .text_xs()
                                .text_color(rgb(theme::text_muted()))
                                .cursor_pointer()
                                .hover(|b| {
                                    b.bg(rgb(theme::bg_title_button_hover()))
                                        .text_color(rgb(theme::text_white()))
                                })
                                .on_click(cx.listener(|v, _, _, cx| {
                                    v.licenses_open = false;
                                    cx.notify();
                                }))
                                .child(text::CLOSE),
                        ),
                )
                .child(
                    div()
                        .id("licenses-scroll")
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .p_4()
                        .text_xs()
                        .text_color(rgb(theme::text_white()))
                        .child(LICENSES_TEXT),
                ),
        )
}
