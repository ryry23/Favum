use super::*;
use std::path::PathBuf;

fn sidebar_rule() -> Div {
    div()
        .flex_none()
        .mx_3()
        .my_1()
        .h(px(1.))
        .bg(rgb(sidebar::RULE))
}
fn section_break() -> Div {
    div()
        .flex_none()
        .w_full()
        .py(px(8.))
        .child(div().h(px(2.)).w_full().bg(rgb(0x8a7d72)))
}
pub(super) struct Browser {
    pub columns: usize,
    pub reveal: bool,
    tree_scroll: ScrollHandle,
    reveal_tree: bool,
    offset: f32,
    generation: Option<u64>,
}
impl Default for Browser {
    fn default() -> Self {
        Self {
            columns: 1,
            reveal: false,
            tree_scroll: ScrollHandle::new(),
            reveal_tree: false,
            offset: 0.,
            generation: None,
        }
    }
}
fn visible(count: usize, columns: usize, height: f32, offset: &mut f32) -> std::ops::Range<usize> {
    *offset = offset.clamp(0., (count.div_ceil(columns) as f32 * 172. - height).max(0.));
    ((*offset / 172.).floor() as usize * columns).min(count)
        ..(((height + *offset) / 172.).ceil() as usize * columns).min(count)
}
impl Viewer {
    fn tree(
        &mut self,
        path: PathBuf,
        depth: usize,
        rows: &mut Vec<AnyElement>,
        cx: &mut Context<Self>,
    ) {
        if depth > 64 {
            return;
        }
        let index = rows.len();
        let open = self.service.is_expanded(&path);
        let active = self.service.folder() == Some(&path);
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
        let mut row = div()
            .flex()
            .relative()
            .flex_none()
            .h(px(28.))
            .pl(px(depth as f32 * 14.))
            .mx_1()
            .rounded_sm()
            .bg(rgb(if active { 0x36312d } else { 0x171717 }))
            .text_color(rgb(if active { 0xffffff } else { 0xcacaca }))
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
                                target: Some(menus::MenuTarget::TreeFolder(folder.clone())),
                            });
                            v.submenu_open = false;
                            cx.notify();
                        }
                    }
                }),
            )
            .items_center();
        if depth >= 1 {
            row = row.child(
                div()
                    .absolute()
                    .left(px(7.))
                    .top_0()
                    .bottom_0()
                    .w(px(1.))
                    .bg(rgb(sidebar::RULE)),
            );
        }
        rows.push(
            row.child(
                div()
                    .id(("toggle", index))
                    .w(px(23.))
                    .flex()
                    .justify_center()
                    .text_color(rgb(0x999999))
                    .cursor_pointer()
                    .child(if open { "▾" } else { "▸" })
                    .on_click(cx.listener(move |v, _, _, cx| {
                        v.command(ViewerCommand::ToggleBranch(toggle.clone()), cx);
                    })),
            )
            .child(
                div()
                    .id(("folder", index))
                    .on_mouse_down(
                        MouseButton::Middle,
                        cx.listener({
                            let target = select.clone();
                            move |v, _, _, cx| {
                                cx.stop_propagation();
                                v.command(ViewerCommand::BackgroundFolder(target.clone()), cx);
                            }
                        }),
                    )
                    .flex_1()
                    .truncate()
                    .cursor_pointer()
                    .hover(|d| d.bg(rgb(0x2c2c2c)))
                    .child(sidebar::folder_icon(false, active).mr_2())
                    .flex()
                    .items_center()
                    .h_full()
                    .min_w_0()
                    .child(div().min_w_0().truncate().child(name))
                    .on_click(cx.listener(move |v, _, _, cx| {
                        if active && !v.service.state().viewing {
                            v.command(ViewerCommand::ToggleBranch(select.clone()), cx);
                        } else if !v.service.is_picking() {
                            v.command(ViewerCommand::OpenFolder(select.clone()), cx);
                        }
                    })),
            )
            .into_any_element(),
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
        let mut pane = div().size_full().text_sm();
        if !self.service.state().viewing {
            pane = pane.bg(rgb(0x101010));
        }
        let generation = self.service.generation();
        if self.browser.generation != Some(generation) {
            self.browser.generation = Some(generation);
            (self.browser.offset, self.browser.reveal) = self.service.restore_position();
            self.browser.reveal_tree = true;
        }
        let mut rows: Vec<AnyElement> = Vec::new();
        let mut split = 0.;
        let opened: Vec<_> = self.service.opened().cloned().collect();
        let favorites: Vec<_> = self.service.favorites().cloned().collect();
        if !opened.is_empty() || !favorites.is_empty() {
            self.sidebar_sections(&mut rows, cx);
            for (i, path) in favorites.iter().enumerate() {
                rows.push(self.favorite_row(i, path.clone(), cx).into_any_element());
            }
            if !favorites.is_empty() && !opened.is_empty() {
                rows.push(section_break().into_any_element());
            }
            let several = opened.len() > 1;
            for (i, path) in opened.iter().enumerate() {
                rows.push(self.opened_row(i, path.clone(), cx).into_any_element());
                let children = if self.service.tree_open() == Some(path) {
                    self.service.ensure_folder(path.clone());
                    self.service
                        .contents(path)
                        .map(|contents| contents.folders.clone())
                        .unwrap_or_default()
                } else {
                    Vec::new()
                };
                for child in children {
                    self.tree(child, 1, &mut rows, cx);
                }
                if several && i + 1 < opened.len() {
                    rows.push(sidebar_rule().into_any_element());
                }
            }
            split = title_bar::split_width(w, self.navigation_width);
            pane = pane
                .child(
                    div()
                        .id("tree")
                        .absolute()
                        .top(px(title_bar::HEIGHT))
                        .bottom_0()
                        .w(px(split))
                        .bg(rgb(0x202124))
                        .bg(rgb(0x171717))
                        .text_size(px(13.))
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
                        .bg(rgb(0x101010))
                        .border_l_1()
                        .border_color(rgb(0x303030))
                        .cursor_col_resize()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|v, _, _, _| v.resizing_navigation = true),
                        ),
                );
            split += 5.;
        }
        if self.service.state().viewing {
            return pane;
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
        let gutter = ((width - columns as f32 * 172.) / 2.).max(0.);
        let mut image_wanted = Vec::new();
        let mut cover_wanted = Vec::new();
        if let Some(c) = contents {
            if count == 0 {
                grid = grid.child(c.error.clone().unwrap_or_else(|| "画像がありません".into()));
            }
            for i in range {
                let mut tile = div()
                    .id(("thumbnail", i))
                    .on_mouse_down(
                        MouseButton::Middle,
                        cx.listener(move |v, _, _, cx| {
                            cx.stop_propagation();
                            v.command(ViewerCommand::BackgroundItem(i), cx);
                        }),
                    )
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |v, event: &MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            v.open_list_menu(i, event.position, cx);
                        }),
                    )
                    .absolute()
                    .left(px(gutter + (i % columns) as f32 * 172. + 6.))
                    .top(px((i / columns) as f32 * 172. + 6. - self.browser.offset))
                    .size(px((width - 12.).clamp(1., 160.)))
                    .border_1()
                    .rounded_sm()
                    .bg(rgb(0x171717))
                    .border_color(rgb(if selected == Some(i) {
                        0xc9b8a8
                    } else {
                        0x242424
                    }))
                    .hover(|d| d.border_color(rgb(0x949494)))
                    .cursor_pointer()
                    .on_click(cx.listener(move |v, e: &ClickEvent, _, cx| {
                        cx.stop_propagation();
                        // A second click can land on a new tile after a folder change.
                        if e.click_count() == 1 {
                            v.command(ViewerCommand::OpenItem(i), cx);
                        }
                    }));
                if let Some(folder) = c.folders.get(i).cloned() {
                    let label = folder
                        .file_name()
                        .unwrap_or(folder.as_os_str())
                        .to_string_lossy()
                        .into_owned();
                    let cover = self
                        .service
                        .cover_image(&folder)
                        .map(|path| self.image_cache.resolve(&self.service.request(path, 256)));
                    if cover.is_none() {
                        self.service.request_cover(folder);
                    }
                    let mut body = tile
                        .flex()
                        .flex_col()
                        .overflow_hidden()
                        .child(div().w_full().flex_1().relative());
                    if let Some(request) = &cover
                        && let Some(image) = self.image_cache.get(request)
                    {
                        let edge = (width - 14.).clamp(1., 120.);
                        let rect = layout::rects(
                            edge,
                            edge,
                            &[self.image_cache.ratio(request).unwrap_or(1.)],
                        )[0];
                        body = div()
                            .id(("thumbnail", i))
                            .on_mouse_down(
                                MouseButton::Middle,
                                cx.listener(move |v, _, _, cx| {
                                    cx.stop_propagation();
                                    v.command(ViewerCommand::BackgroundItem(i), cx);
                                }),
                            )
                            .on_mouse_down(
                                MouseButton::Right,
                                cx.listener(move |v, event: &MouseDownEvent, _, cx| {
                                    cx.stop_propagation();
                                    v.open_list_menu(i, event.position, cx);
                                }),
                            )
                            .absolute()
                            .left(px(gutter + (i % columns) as f32 * 172. + 6.))
                            .top(px((i / columns) as f32 * 172. + 6. - self.browser.offset))
                            .size(px((width - 12.).clamp(1., 160.)))
                            .border_1()
                            .rounded_sm()
                            .bg(rgb(0x171717))
                            .border_color(rgb(if selected == Some(i) {
                                0xc9b8a8
                            } else {
                                0x242424
                            }))
                            .hover(|d| d.border_color(rgb(0x949494)))
                            .cursor_pointer()
                            .on_click(cx.listener(move |v, e: &ClickEvent, _, cx| {
                                cx.stop_propagation();
                                if e.click_count() == 1 {
                                    v.command(ViewerCommand::OpenItem(i), cx);
                                }
                            }))
                            .flex()
                            .flex_col()
                            .overflow_hidden()
                            .child(
                                div().relative().flex_1().w_full().child(
                                    img(image)
                                        .absolute()
                                        .left(px(rect[0]))
                                        .top(px(rect[1]))
                                        .w(px(rect[2]))
                                        .h(px(rect[3]))
                                        .object_fit(ObjectFit::Contain),
                                ),
                            );
                    } else {
                        body = body.child(
                            div()
                                .flex_1()
                                .w_full()
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(sidebar::folder_icon(true, false)),
                        );
                    }
                    if let Some(request) = cover.filter(|request| !self.image_cache.failed(request))
                    {
                        cover_wanted.push(request);
                    }
                    grid = grid.child(
                        body.child(
                            div()
                                .h(px(28.))
                                .w_full()
                                .flex()
                                .items_center()
                                .gap_1()
                                .px_1()
                                .child(sidebar::folder_icon(false, false))
                                .child(div().flex_1().truncate().child(label)),
                        ),
                    );
                    continue;
                }
                if let Some(index) = c.document_index(i) {
                    let label = c.documents[index]
                        .file_name()
                        .unwrap_or(c.documents[index].as_os_str())
                        .to_string_lossy()
                        .into_owned();
                    grid = grid.child(
                        tile.flex()
                            .flex_col()
                            .items_center()
                            .justify_center()
                            .overflow_hidden()
                            .gap_3()
                            .px_2()
                            .child(sidebar::document_icon())
                            .child(div().w_full().text_center().truncate().child(label)),
                    );
                    continue;
                }
                let Some(index) = c.image_index(i) else {
                    continue;
                };
                let r = self
                    .image_cache
                    .resolve(&self.service.request(c.images[index].path.clone(), 256));
                if let Some(image) = self.image_cache.get(&r) {
                    let edge = (width - 14.).clamp(1., 158.);
                    let rect =
                        layout::rects(edge, edge, &[self.image_cache.ratio(&r).unwrap_or(1.)])[0];
                    tile = tile.overflow_hidden().child(
                        img(image)
                            .absolute()
                            .left(px(rect[0]))
                            .top(px(rect[1]))
                            .w(px(rect[2]))
                            .h(px(rect[3]))
                            .object_fit(ObjectFit::Contain),
                    );
                } else if self.image_cache.failed(&r) {
                    tile = tile.child("×");
                }
                grid = grid.child(tile);
                image_wanted.push(r);
            }
        }
        let (keep, missing) = self
            .image_cache
            .prepare(&image_wanted, &cover_wanted, |image| {
                let _ = window.drop_image(image);
            });
        self.service.request_images(&keep, &image_wanted, missing);
        if let Some(e) = self.service.error()
            && self.service.tab_count() > 0
        {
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
    fn open_list_menu(&mut self, index: usize, position: Point<Pixels>, cx: &mut Context<Self>) {
        if self.service.is_picking() {
            return;
        }
        let Some(contents) = self.service.current_contents() else {
            return;
        };
        let Some(path) = contents.path_at(index).map(std::path::Path::to_path_buf) else {
            return;
        };
        let file = contents.folders.get(index).is_none();
        self.menu = Some(menus::Popup::list(position, index, path, file));
        self.submenu_open = false;
        cx.notify();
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
