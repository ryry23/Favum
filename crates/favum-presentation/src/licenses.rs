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
        .bg(rgba(theme::bg_modal_scrim()))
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
            ui::popup()
                .id("licenses-dialog")
                .w(px(dialog_w))
                .h(px(dialog_h))
                .flex()
                .flex_col()
                .overflow_hidden()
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
                                .text_size(px(theme::TEXT_SIZE_MD))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(theme::text_primary()))
                                .child(text::LICENSES),
                        )
                        .child(
                            ui::small_icon_button("licenses-close", 28., 28.)
                                .font_family(theme::FONT_ICON)
                                .text_size(px(theme::TEXT_SIZE_XS))
                                .text_color(rgb(theme::text_muted()))
                                .cursor_pointer()
                                .hover(|b| {
                                    b.bg(rgb(theme::bg_control_hover()))
                                        .text_color(rgb(theme::text_primary()))
                                })
                                .tooltip(|_, cx| ui::tip_view(text::CLOSE, cx))
                                .on_click(cx.listener(|v, _, _, cx| {
                                    v.licenses_open = false;
                                    cx.notify();
                                }))
                                .child(theme::ICON_CLOSE),
                        ),
                )
                .child(
                    div()
                        .id("licenses-scroll")
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .p_4()
                        .text_size(px(theme::TEXT_SIZE_SM))
                        .text_color(rgb(theme::text_primary()))
                        .child(LICENSES_TEXT),
                ),
        )
}
