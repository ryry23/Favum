use super::*;
use std::path::PathBuf;
pub(super) const SAND: u32 = 0xc9b8a8;
pub(super) const LINE: u32 = 0x303030;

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
    pub(super) fn sidebar_sections(&self, rows: &mut Vec<Div>, cx: &mut Context<Self>) {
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
                        v.command(ViewerCommand::ToggleFavorite(current.clone()), cx)
                    })),
            );
        }
        rows.push(header);
        for (i, path) in self.service.favorites().enumerate() {
            rows.push(self.favorite_row(i, path.clone(), cx));
        }
        rows.push(div().flex_none().mx_3().my_1().h(px(1.)).bg(rgb(LINE)));
        rows.push(heading("フォルダ"));
    }
    fn favorite_row(&self, i: usize, path: PathBuf, cx: &mut Context<Self>) -> Div {
        let label = path
            .file_name()
            .unwrap_or(path.as_os_str())
            .to_string_lossy()
            .into_owned();
        let remove = path.clone();
        div()
            .flex_none()
            .h(px(28.))
            .flex()
            .items_center()
            .px_3()
            .gap_2()
            .child(glyph("\u{e735}", 12.).text_color(rgb(SAND)))
            .child(
                div()
                    .id(("favorite", i))
                    .on_mouse_down(
                        MouseButton::Middle,
                        cx.listener({
                            let target = path.clone();
                            move |v, _, _, cx| {
                                cx.stop_propagation();
                                v.command(ViewerCommand::BackgroundFolder(target.clone()), cx);
                            }
                        }),
                    )
                    .flex_1()
                    .truncate()
                    .cursor_pointer()
                    .text_color(rgb(if self.service.folder() == Some(&path) {
                        SAND
                    } else {
                        0xd6d6d6
                    }))
                    .hover(|s| s.text_color(rgb(0xffffff)))
                    .child(label)
                    .on_click(cx.listener(move |v, _, _, cx| {
                        v.command(ViewerCommand::OpenFolder(path.clone()), cx)
                    })),
            )
            .child(
                div()
                    .id(("unpin", i))
                    .cursor_pointer()
                    .p_1()
                    .text_color(rgb(0x989898))
                    .hover(|s| s.text_color(rgb(0xffffff)))
                    .child(glyph("\u{e711}", 10.))
                    .on_click(cx.listener(move |v, _, _, cx| {
                        v.command(ViewerCommand::ToggleFavorite(remove.clone()), cx)
                    })),
            )
    }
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
