use super::*;

pub(super) const HEIGHT: f32 = 36.;
const BUTTONS: [(&str, &str, Option<Step>); 4] = [
    ("\u{e700}", "メニュー", None),
    ("\u{e72b}", "戻る（Alt + ←）", Some(Step::Back)),
    ("\u{e72a}", "進む（Alt + →）", Some(Step::Forward)),
    ("\u{e74a}", "親フォルダへ移動（Backspace）", Some(Step::Up)),
];
impl Viewer {
    pub(super) fn title_bar(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let mut bar = div()
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .h(px(HEIGHT))
            .flex()
            .bg(rgb(0x242528));
        let mut tip = None;
        if !self.service.state().viewing {
            for (i, (icon, label, step)) in BUTTONS.into_iter().enumerate() {
                let enabled = step.map_or(!self.service.is_picking(), |step| {
                    self.service.can_navigate(step)
                });
                let mut button = div()
                    .id(("nav", i))
                    .font_family("Segoe MDL2 Assets")
                    .text_size(px(15.))
                    .h_full()
                    .w(px(38.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(rgb(if enabled { 0xe5e7eb } else { 0x62656b }))
                    .child(icon);
                if enabled {
                    button = button
                        .cursor_pointer()
                        .hover(|b| b.bg(rgb(0x404248)))
                        .on_hover(cx.listener(move |v, over: &bool, _, cx| {
                            if *over {
                                v.hover_nav = Some(i)
                            } else if v.hover_nav == Some(i) {
                                v.hover_nav = None;
                            }
                            cx.notify();
                        }))
                        .on_click(cx.listener(move |v, _, _, cx| {
                            v.hover_nav = None;
                            if let Some(step) = step {
                                v.command(ViewerCommand::Navigate(step), cx);
                            } else if !v.service.is_picking() {
                                v.menu = Some(point(px(0.), px(HEIGHT)));
                                cx.notify();
                            }
                        }));
                    if self.hover_nav == Some(i) && self.menu.is_none() {
                        tip = Some(
                            div()
                                .absolute()
                                .top(px(HEIGHT + 3.))
                                .left(px(i as f32 * 38.))
                                .text_sm()
                                .px_2()
                                .py_1()
                                .bg(rgb(0x34363b))
                                .child(label),
                        );
                    }
                }
                bar = bar.child(button);
            }
        }
        bar = bar.child(
            div()
                .flex_1()
                .h_full()
                .window_control_area(WindowControlArea::Drag),
        );
        for (area, icon, color) in [
            (WindowControlArea::Min, "\u{e921}", 0x404248),
            (
                WindowControlArea::Max,
                if window.is_maximized() {
                    "\u{e923}"
                } else {
                    "\u{e922}"
                },
                0x404248,
            ),
            (WindowControlArea::Close, "\u{e8bb}", 0xc42b1c),
        ] {
            bar = bar.child(
                div()
                    .h_full()
                    .w(px(46.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .font_family("Segoe MDL2 Assets")
                    .text_size(px(10.))
                    .hover(move |b| b.bg(rgb(color)))
                    .child(icon)
                    .window_control_area(area),
            );
        }
        bar.children(tip)
    }
}
