use super::*;
pub(super) struct Popup {
    pub main_menu: bool,
    pub position: Point<Pixels>,
    pub folder: Option<std::path::PathBuf>,
}
impl Popup {
    pub fn main(position: Point<Pixels>) -> Self {
        Self {
            main_menu: true,
            ..Self::new(position)
        }
    }
    pub fn new(position: Point<Pixels>) -> Self {
        Self {
            main_menu: false,
            position,
            folder: None,
        }
    }
}
fn submenu(label: &'static str, cx: &mut Context<Viewer>) -> Stateful<Div> {
    item("submenu", label)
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
        .hover(|d| d.bg(rgb(0x36312d)))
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
        .bg(rgb(0x202020))
        .rounded_md()
        .text_size(px(13.))
        .border_1()
        .border_color(rgb(0x47494c))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
}
impl Viewer {
    pub(super) fn popup(
        &self,
        popup: &Popup,
        w: f32,
        h: f32,
        fullscreen: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let pos = popup.position;
        let viewing = !popup.main_menu && self.service.state().viewing;
        let folder_menu = popup.folder.is_some();
        let x = f32::from(pos.x).min((w - if folder_menu { 360. } else { 182. }).max(0.));
        let y = f32::from(pos.y).min((h - if folder_menu { 76. } else { 112. }).max(0.));
        let mut overlay = div()
            .absolute()
            .inset_0()
            .text_sm()
            .occlude()
            .on_mouse_down(
                MouseButton::Middle,
                cx.listener(|v, _, window, cx| {
                    if v.service.state().viewing && !v.service.is_picking() {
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
            );
        let mut menu = panel(x, y);
        if let Some(folder) = popup.folder.clone() {
            {
                let path = folder.clone();
                let label = if self.service.favorites().any(|p| p == &path) {
                    "お気に入りから削除"
                } else {
                    "お気に入りに追加"
                };
                menu = menu.child(item("favorite-toggle", label).on_click(cx.listener(
                    move |v, _, _, cx| v.command(ViewerCommand::ToggleFavorite(path.clone()), cx),
                )));
            }
            overlay = overlay.child(menu.child(submenu("開く　　　　　　 ▶", cx)));
            if self.submenu_open {
                overlay = overlay.child(panel(x + 180., y).child(
                    item("explorer", "エクスプローラ").on_click(cx.listener(move |v, _, _, cx| {
                        v.command(ViewerCommand::OpenInExplorer(folder.clone()), cx)
                    })),
                ));
            }
            return overlay;
        }
        if viewing {
            menu = menu.child(submenu("表示モード　　　 ▶", cx));
            if fullscreen || self.service.can_navigate(Step::Back) {
                menu = menu.child(separator()).child(
                    item(
                        "close",
                        if fullscreen {
                            "全画面を解除　Esc"
                        } else {
                            "一覧に戻る　Esc"
                        },
                    )
                    .on_click(cx.listener(|v, _, window, cx| {
                        v.menu = None;
                        v.submenu_open = false;
                        v.escape(window, cx)
                    })),
                );
            }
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
        if viewing && self.submenu_open {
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
                let mark = if self.service.display_mode() == mode {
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
