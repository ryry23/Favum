use super::*;
fn separator() -> Div {
    div().h(px(1.)).bg(rgb(0x48494c))
}
fn item(id: &'static str, label: impl Into<SharedString>) -> Stateful<Div> {
    div()
        .id(id)
        .h(px(32.))
        .px_2()
        .flex()
        .items_center()
        .cursor_pointer()
        .hover(|d| d.bg(rgb(0x394c66)))
        .child(label.into())
}
fn panel(x: f32, y: f32) -> Div {
    div()
        .absolute()
        .left(px(x))
        .top(px(y))
        .w(px(180.))
        .p_1()
        .bg(rgb(0x28292c))
        .border_1()
        .border_color(rgb(0x47494c))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
}
impl Viewer {
    pub(super) fn popup(&self, pos: Point<Pixels>, w: f32, h: f32, cx: &mut Context<Self>) -> Div {
        let viewing = self.service.state().viewing;
        let x = f32::from(pos.x).min((w - 182.).max(0.));
        let y = f32::from(pos.y).min((h - 112.).max(0.));
        let mut overlay = div()
            .absolute()
            .inset_0()
            .text_sm()
            .occlude()
            .on_mouse_down(
                MouseButton::Middle,
                cx.listener(|v, _, _, cx| {
                    if v.service.state().viewing && !v.service.is_picking() {
                        cx.stop_propagation();
                        v.escape(cx);
                    }
                }),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|v, _, _, cx| {
                    v.menu = None;
                    v.modes = false;
                    cx.stop_propagation();
                    cx.notify();
                }),
            );
        let mut menu = panel(x, y);
        if viewing {
            menu = menu
                .child(
                    item("modes", "表示モード　　　 ▶")
                        .on_hover(cx.listener(|v, over: &bool, _, cx| {
                            if *over && !v.modes {
                                v.modes = true;
                                cx.notify();
                            }
                        }))
                        .on_click(cx.listener(|v, _, _, cx| {
                            v.modes = true;
                            cx.notify();
                        })),
                )
                .child(separator())
                .child(
                    item("close", "画像を閉じる　Esc").on_click(
                        cx.listener(|v, _, _, cx| v.command(ViewerCommand::ShowList, cx)),
                    ),
                );
        } else {
            menu = menu.child(
                item("open", "フォルダを開く… Ctrl+O")
                    .on_click(cx.listener(|v, _, _, cx| v.command(ViewerCommand::PickFolder, cx))),
            );
        }
        overlay = overlay.child(
            menu.child(separator())
                .child(item("quit", "終了").on_click(|_, window, _| window.remove_window())),
        );
        if viewing && self.modes {
            let mut sub = panel(
                if x + 360. <= w {
                    x + 180.
                } else {
                    (x - 180.).max(0.)
                },
                y,
            );
            for (id, label, mode) in [
                ("single", "通常表示", DisplayMode::Single),
                ("spread", "見開き表示", DisplayMode::Spread),
            ] {
                let mark = if self.service.state().display_mode == mode {
                    "●"
                } else {
                    "○"
                };
                sub = sub.child(item(id, format!("{mark}  {label}")).on_click(cx.listener(
                    move |v, _, _, cx| v.command(ViewerCommand::SetDisplayMode(mode), cx),
                )));
            }
            overlay = overlay.child(sub);
        }
        overlay
    }
}
