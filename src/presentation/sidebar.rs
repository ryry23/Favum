use super::*;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy)]
struct NavSpec {
    star: bool,
    open: bool,
    open_with: fn(PathBuf) -> ViewerCommand,
    middle: fn(PathBuf) -> ViewerCommand,
    menu: fn(PathBuf) -> menus::MenuTarget,
}
pub(super) const SAND: u32 = 0xc9b8a8;
pub(super) const LINE: u32 = 0x303030;
pub(super) const RULE: u32 = 0x48494c;

pub(super) fn glyph(icon: &'static str, size: f32) -> Div {
    div()
        .font_family("Segoe MDL2 Assets")
        .text_size(px(size))
        .child(icon)
}

fn heading(label: &'static str) -> Div {
    div()
        .flex_none()
        .h(px(36.))
        .flex()
        .items_center()
        .justify_between()
        .px_3()
        .text_size(px(11.))
        .text_color(rgb(0xb2b2b2))
        .child(label)
}

impl Viewer {
    pub(super) fn sidebar_sections(&self, rows: &mut Vec<AnyElement>, cx: &mut Context<Self>) {
        let mut header = heading("お気に入り");
        if let Some(current) = self.service.folder().cloned() {
            let marked = self.service.favorites().any(|p| p == &current);
            header = header.child(
                div()
                    .id("pin-current")
                    .cursor_pointer()
                    .p_1()
                    .text_color(rgb(if marked { SAND } else { 0xb2b2b2 }))
                    .hover(|s| s.text_color(rgb(0xffffff)))
                    .child(glyph(if marked { "\u{e735}" } else { "\u{e734}" }, 15.))
                    .on_click(cx.listener(move |v, _, _, cx| {
                        v.command(ViewerCommand::AddFavorite(current.clone()), cx)
                    })),
            );
        }
        rows.push(header.into_any_element());
    }
    fn entry_label(&self, peers: &[PathBuf], path: &Path, hovered: bool) -> String {
        let name = path
            .file_name()
            .unwrap_or(path.as_os_str())
            .to_string_lossy()
            .into_owned();
        let duplicate = peers
            .iter()
            .filter(|peer| peer.file_name() == path.file_name())
            .count()
            > 1;
        if duplicate && hovered {
            dunce::simplified(path).to_string_lossy().into_owned()
        } else if duplicate {
            path.parent()
                .and_then(|parent| parent.file_name())
                .map(|parent| format!("{name} — {}", parent.to_string_lossy()))
                .unwrap_or(name)
        } else {
            name
        }
    }
    pub(super) fn favorite_row(
        &self,
        i: usize,
        path: PathBuf,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let peers: Vec<_> = self.service.favorites().cloned().collect();
        let hovered = self.hover_favorite.as_ref() == Some(&path);
        let label = self.entry_label(&peers, &path, hovered);
        self.nav_row(
            ("favorite", i),
            path,
            label,
            NavSpec {
                star: true,
                open: false,
                open_with: ViewerCommand::OpenFavorite,
                middle: ViewerCommand::BackgroundFavorite,
                menu: menus::MenuTarget::Favorite,
            },
            cx,
        )
    }
    pub(super) fn opened_row(
        &self,
        i: usize,
        path: PathBuf,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let peers: Vec<_> = self.service.opened().cloned().collect();
        let hovered = self.hover_favorite.as_ref() == Some(&path);
        let label = self.entry_label(&peers, &path, hovered);
        let open = self.service.tree_open() == Some(&path);
        self.nav_row(
            ("opened", i),
            path,
            label,
            NavSpec {
                star: false,
                open,
                open_with: ViewerCommand::OpenOpened,
                middle: ViewerCommand::BackgroundOpened,
                menu: menus::MenuTarget::Registered,
            },
            cx,
        )
    }
    fn nav_row(
        &self,
        id: impl Into<ElementId>,
        path: PathBuf,
        label: String,
        spec: NavSpec,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let mut row = div()
            .id(id)
            .flex_none()
            .h(px(28.))
            .w_full()
            .flex()
            .items_center()
            .px_3()
            .gap_2()
            .bg(rgb(if spec.open {
                0x36312d
            } else if spec.star {
                0x241f1c
            } else {
                0x171717
            }))
            .cursor_pointer()
            .on_hover(cx.listener({
                let target = path.clone();
                move |v, over: &bool, _, cx| {
                    if *over {
                        v.hover_favorite = Some(target.clone());
                    } else if v.hover_favorite.as_ref() == Some(&target) {
                        v.hover_favorite = None;
                    }
                    cx.notify();
                }
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener({
                    let folder = path.clone();
                    move |v, event: &MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        if !v.service.is_picking() {
                            v.menu = Some(menus::Popup {
                                main_menu: false,
                                position: event.position,
                                target: Some((spec.menu)(folder.clone())),
                            });
                            v.submenu_open = false;
                            cx.notify();
                        }
                    }
                }),
            )
            .on_mouse_down(
                MouseButton::Middle,
                cx.listener({
                    let target = path.clone();
                    let middle = spec.middle;
                    move |v, _, _, cx| {
                        cx.stop_propagation();
                        v.command(middle(target.clone()), cx);
                    }
                }),
            )
            .on_click(cx.listener(move |v, _, _, cx| {
                v.command((spec.open_with)(path.clone()), cx);
            }));
        if spec.star {
            row = row.child(glyph("\u{e735}", 12.).text_color(rgb(SAND)));
        }
        row.text_color(rgb(if spec.open { 0xffffff } else { 0xd6d6d6 }))
            .child(div().flex_1().min_w_0().truncate().child(label))
    }
}
pub(super) fn document_icon() -> Div {
    let ink = rgb(0xa7a7a7);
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
                .bg(rgb(0x171717))
                .border_color(ink),
        )
}
pub(super) fn folder_icon(large: bool, selected: bool) -> Div {
    let ink = rgb(if selected || large { SAND } else { 0xa7a7a7 });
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
                .bg(rgb(0x282522)),
        )
}
