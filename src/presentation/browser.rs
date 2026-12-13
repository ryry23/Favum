use super::*;
use std::{collections::HashSet, path::PathBuf};
pub(super) struct Browser {
    pub width: f32,
    pub dragging: bool,
    pub columns: usize,
    pub reveal: bool,
    tree_scroll: ScrollHandle,
    reveal_tree: bool,
    offset: f32,
    generation: Option<u64>,
    expanded: HashSet<PathBuf>,
    root: Option<PathBuf>,
}
impl Default for Browser {
    fn default() -> Self {
        Self {
            width: 200.,
            dragging: false,
            columns: 1,
            reveal: false,
            tree_scroll: ScrollHandle::new(),
            reveal_tree: false,
            offset: 0.,
            generation: None,
            expanded: Default::default(),
            root: None,
        }
    }
}
fn visible(count: usize, columns: usize, height: f32, offset: &mut f32) -> std::ops::Range<usize> {
    *offset = offset.clamp(0., (count.div_ceil(columns) as f32 * 172. - height).max(0.));
    ((*offset / 172.).floor() as usize * columns).min(count)
        ..(((height + *offset) / 172.).ceil() as usize * columns).min(count)
}
impl Viewer {
    fn tree(&mut self, path: PathBuf, depth: usize, rows: &mut Vec<Div>, cx: &mut Context<Self>) {
        if depth > 64 {
            return;
        }
        let index = rows.len();
        let open = self.browser.expanded.contains(&path);
        let active = self.service.settings().folder.as_ref() == Some(&path);
        if active && self.browser.reveal_tree {
            self.browser.tree_scroll.scroll_to_item(index);
            self.browser.reveal_tree = false;
        }
        let name = path
            .file_name()
            .unwrap_or(path.as_os_str())
            .to_string_lossy()
            .into_owned();
        let toggle = path.clone();
        let select = path.clone();
        rows.push(
            div()
                .flex()
                .flex_none()
                .h(px(28.))
                .pl(px(depth as f32 * 14.))
                .items_center()
                .child(
                    div()
                        .id(("toggle", index))
                        .w(px(23.))
                        .cursor_pointer()
                        .child(if open { "▾" } else { "▸" })
                        .on_click(cx.listener(move |v, _, _, cx| {
                            if !v.browser.expanded.remove(&toggle) {
                                v.browser.expanded.insert(toggle.clone());
                            }
                            cx.notify();
                        })),
                )
                .child(
                    div()
                        .id(("folder", index))
                        .flex_1()
                        .truncate()
                        .cursor_pointer()
                        .bg(rgb(if active { 0x314763 } else { 0x202124 }))
                        .hover(|d| d.bg(rgb(0x39404a)))
                        .child(name)
                        .on_click(cx.listener(move |v, _, _, cx| {
                            v.command(ViewerCommand::OpenFolder(select.clone()), cx)
                        })),
                ),
        );
        if open {
            self.service.ensure_folder(path.clone());
            if let Some(c) = self.service.contents(&path) {
                for child in &c.folders {
                    self.tree(child.clone(), depth + 1, rows, cx);
                }
            }
        }
    }
    pub(super) fn browse(
        &mut self,
        w: f32,
        h: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut pane = div().size_full().bg(rgb(0x18191b)).text_sm();
        let generation = self.service.generation();
        if self.browser.generation != Some(generation) {
            self.browser.generation = Some(generation);
            (self.browser.offset, self.browser.reveal) = self.service.restore_position();
            self.browser.reveal_tree = true;
            let root = self.service.settings().root.clone();
            if self.browser.root != root {
                self.browser.expanded.clear();
                self.browser.root = root.clone();
            }
            if let (Some(root), Some(folder)) = (root, self.service.settings().folder.as_ref()) {
                self.browser.expanded.insert(root.clone());
                for p in folder.ancestors().take_while(|p| p.starts_with(&root)) {
                    self.browser.expanded.insert(p.to_owned());
                }
            }
        }
        let mut rows = vec![];
        let mut split = 0.;
        if let Some(root) = self.browser.root.clone() {
            self.tree(root, 0, &mut rows, cx);
            split = self.browser.width.clamp(90., (w - 130.).max(90.));
            pane = pane
                .child(
                    div()
                        .id("tree")
                        .absolute()
                        .top(px(title_bar::HEIGHT))
                        .bottom_0()
                        .w(px(split))
                        .bg(rgb(0x202124))
                        .flex()
                        .flex_col()
                        .overflow_y_scroll()
                        .track_scroll(&self.browser.tree_scroll)
                        .children(rows),
                )
                .child(
                    div()
                        .absolute()
                        .left(px(split))
                        .top(px(title_bar::HEIGHT))
                        .bottom_0()
                        .w(px(5.))
                        .bg(rgb(0x353639))
                        .cursor_col_resize()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|v, _, _, _| v.browser.dragging = true),
                        ),
                );
            split += 5.;
        }
        let height = (h - title_bar::HEIGHT).max(0.);
        let width = (w - split).max(1.);
        let columns = ((width / 172.).floor() as usize).max(1);
        self.browser.columns = columns;
        let contents = self.service.current_contents();
        let count = contents.as_ref().map_or(0, |c| c.item_count());
        let selected = self.service.list_selection();
        if self.browser.reveal {
            self.browser.reveal = false;
            let y = (selected.unwrap_or(0) / columns) as f32 * 172.;
            self.browser.offset = self.browser.offset.min(y).max(y + 172. - height);
        }
        let range = visible(count, columns, height, &mut self.browser.offset);
        let mut grid = div()
            .absolute()
            .left(px(split))
            .top(px(title_bar::HEIGHT))
            .right_0()
            .bottom_0()
            .overflow_hidden()
            .on_scroll(cx.listener(|v, e: &ScrollEvent, _, cx| {
                if v.menu.is_none() {
                    v.browser.offset -= f32::from(e.delta.pixel_delta(px(44.)).y);
                    cx.notify();
                }
            }));
        let mut wanted = vec![];
        if let Some(c) = contents {
            if count == 0 {
                grid = grid.child(c.error.clone().unwrap_or_else(|| "項目がありません".into()));
            }
            for i in range {
                let mut tile = div()
                    .id(("thumbnail", i))
                    .absolute()
                    .left(px((i % columns) as f32 * 172. + 6.))
                    .top(px((i / columns) as f32 * 172. + 6. - self.browser.offset))
                    .size(px((width - 12.).clamp(1., 160.)))
                    .bg(rgb(0x131416))
                    .border_1()
                    .border_color(rgb(if selected == Some(i) {
                        0x64a0e6
                    } else {
                        0x131416
                    }))
                    .hover(|d| d.border_color(rgb(0x949494)))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |v, e: &MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            v.command(
                                if e.click_count == 2 {
                                    ViewerCommand::OpenItem(i)
                                } else {
                                    ViewerCommand::SelectItem(i)
                                },
                                cx,
                            );
                        }),
                    );
                if let Some(folder) = c.folders.get(i) {
                    let label = folder
                        .file_name()
                        .unwrap_or(folder.as_os_str())
                        .to_string_lossy()
                        .into_owned();
                    let icon = div()
                        .w(px(80.))
                        .child(div().w(px(32.)).h(px(8.)).rounded_t_md().bg(rgb(0xd4a651)))
                        .child(div().w_full().h(px(52.)).rounded_b_md().bg(rgb(0xf1c674)));
                    grid = grid.child(
                        tile.flex()
                            .flex_col()
                            .items_center()
                            .justify_center()
                            .overflow_hidden()
                            .gap_3()
                            .px_2()
                            .child(icon)
                            .child(div().w_full().text_center().truncate().child(label)),
                    );
                    continue;
                }
                let Some(index) = c.image_index(i) else {
                    continue;
                };
                let r = self.service.request(c.images[index].path.clone(), 256);
                if let Some(image) = self.images.get(&r) {
                    let edge = (width - 14.).clamp(1., 158.);
                    let rect = layout::rects(edge, edge, &[self.images.ratio(&r).unwrap_or(1.)])[0];
                    tile = tile.overflow_hidden().child(
                        img(image)
                            .absolute()
                            .left(px(rect[0]))
                            .top(px(rect[1]))
                            .w(px(rect[2]))
                            .h(px(rect[3]))
                            .object_fit(ObjectFit::Contain),
                    );
                } else if self.images.failed(&r) {
                    tile = tile.child("×");
                }
                grid = grid.child(tile);
                wanted.push(r);
            }
        }
        let (keep, missing) = self.images.prepare(&wanted, &[], |image| {
            let _ = window.drop_image(image);
        });
        self.service.request_images(&keep, missing);
        if let Some(e) = self.service.error() {
            grid = grid.child(
                div()
                    .absolute()
                    .bottom_0()
                    .bg(rgb(0x422020))
                    .child(e.to_owned()),
            );
        }
        pane = pane.child(grid);
        self.service.remember_offset(self.browser.offset);
        pane
    }
}
#[cfg(test)]
mod tests {
    use super::visible;
    #[test]
    fn visible_rows_include_partial_edges_and_clamp_after_resize() {
        let mut y = 170.;
        assert_eq!(visible(100, 4, 180., &mut y), 0..12);
        y = 9999.;
        assert_eq!(visible(10, 4, 172., &mut y), 8..10);
        assert_eq!(visible(10, 6, 400., &mut y), 0..10);
        assert_eq!(y, 0.);
    }
}
