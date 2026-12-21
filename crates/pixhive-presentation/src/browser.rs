// サムネイル一覧（グリッド計算・スクロール・選択・描画）が Browser の状態を共有するため1ファイルにまとめている。
// フォルダツリーは nav_tree.rs へ分離済み。
use super::*;
use pixhive_application::{browsing::FolderContents, loading::ImageRequest};

const SCROLL_SETTLE_MS: u64 = 50;

pub(super) struct Browser {
    columns: usize,
    reveal: bool,
    tree_offset: f32,
    reveal_tree: bool,
    offset: f32,
    list_width: f32,
    thumbnail_wheel: f32,
    generation: Option<u64>,
    scroll_active: bool,
    scroll_token: u64,
}
impl Browser {
    pub(super) fn columns(&self) -> usize {
        self.columns
    }
    pub(super) fn set_reveal(&mut self, reveal: bool) {
        self.reveal = reveal;
    }
    pub(super) fn tree_offset(&self) -> f32 {
        self.tree_offset
    }
    pub(super) fn set_tree_offset(&mut self, offset: f32) {
        self.tree_offset = offset;
    }
    pub(super) fn reveal_tree(&self) -> bool {
        self.reveal_tree
    }
    pub(super) fn set_reveal_tree(&mut self, reveal: bool) {
        self.reveal_tree = reveal;
    }
    pub(super) fn scroll_tree(&mut self, delta: f32) {
        self.tree_offset -= delta;
    }
    pub(super) fn anchor_offset(&mut self, old_pitch: f32, new_pitch: f32) {
        self.offset = layout::anchored_offset(
            self.offset,
            self.columns,
            old_pitch,
            new_pitch,
            self.list_width,
        );
    }
    pub(super) fn thumbnail_wheel_steps(&mut self, y: f32, precise: bool) -> i32 {
        layout::thumbnail_scroll_steps(&mut self.thumbnail_wheel, y, precise)
    }
}
impl Default for Browser {
    fn default() -> Self {
        Self {
            columns: 1,
            reveal: false,
            tree_offset: 0.,
            reveal_tree: false,
            offset: 0.,
            list_width: 0.,
            thumbnail_wheel: 0.,
            generation: None,
            scroll_active: false,
            scroll_token: 0,
        }
    }
}
impl EventEmitter<ViewerCommand> for Browser {}

fn visible(
    count: usize,
    columns: usize,
    height: f32,
    pitch: f32,
    offset: &mut f32,
) -> std::ops::Range<usize> {
    let pitch = pitch.max(1.);
    *offset = offset.clamp(
        0.,
        (count.div_ceil(columns) as f32 * pitch - height).max(0.),
    );
    ((*offset / pitch).floor() as usize * columns).min(count)
        ..(((height + *offset) / pitch).ceil() as usize * columns).min(count)
}

struct GridLayout {
    columns: usize,
    pitch: f32,
    drawn: f32,
    request_edge: u32,
    gutter: f32,
    inset: f32,
    offset: f32,
}

impl Viewer {
    fn mark_scroll_active(&mut self, cx: &mut Context<Self>) {
        let token = self.browser.update(cx, |b, _| {
            b.scroll_active = true;
            b.scroll_token = b.scroll_token.wrapping_add(1);
            b.scroll_token
        });
        let browser = self.browser.clone();
        cx.spawn(async move |view, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(SCROLL_SETTLE_MS))
                .await;
            let settled = browser.update(cx, |b, _| {
                if b.scroll_token == token && b.scroll_active {
                    b.scroll_active = false;
                    true
                } else {
                    false
                }
            });
            if settled {
                let _ = view.update(cx, |_, cx| cx.notify());
            }
        })
        .detach();
    }
    #[expect(
        clippy::too_many_lines,
        reason = "サムネイル一覧のレイアウト計算と GPUI 組み立て・スクロール同期を一か所にまとめている"
    )]
    pub(super) fn browse(
        &mut self,
        w: f32,
        h: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut pane = div().size_full().text_sm();
        if !self.service.view_model().state().viewing {
            pane = pane.bg(rgb(theme::BG_LIST));
        }
        let generation = self.service.view_model().generation();
        let (restore_offset, restore_reveal) = self.service.view_model().restore_position();
        self.browser.update(cx, |b, _| {
            if b.generation != Some(generation) {
                b.generation = Some(generation);
                (b.offset, b.reveal) = (restore_offset, restore_reveal);
                b.reveal_tree = true;
                b.scroll_active = false;
                b.scroll_token = b.scroll_token.wrapping_add(1);
            }
        });
        let mut split = 0.;
        if let Some((tree, divider, next_split)) = self.nav_tree_panel(w, h, cx) {
            pane = pane.child(tree).child(divider);
            split = next_split;
        }
        if self.service.view_model().state().viewing {
            return pane;
        }
        let height = (h - title_bar::HEIGHT).max(0.);
        let width = (w - split).max(1.);
        if self.service.view_model().is_home() {
            return pane.child(
                div()
                    .absolute()
                    .left(px(split))
                    .top(px(title_bar::HEIGHT))
                    .right_0()
                    .bottom_0()
                    .overflow_hidden()
                    .child(self.render_home(width, height, window, cx)),
            );
        }
        let breadcrumb = self.breadcrumb_segments();
        let top = title_bar::HEIGHT
            + if breadcrumb.is_some() {
                breadcrumb::HEIGHT
            } else {
                0.
            };
        if let Some(segments) = breadcrumb.as_deref() {
            pane = pane.child(
                div()
                    .absolute()
                    .left(px(split))
                    .top(px(title_bar::HEIGHT))
                    .right_0()
                    .h(px(breadcrumb::HEIGHT))
                    .child(self.render_breadcrumb(segments, width, cx)),
            );
        }
        let height = (h - top).max(0.);
        let edge = self.service.view_model().thumbnail_edge();
        let pitch = pixhive_application::settings::thumbnail_pitch(edge);
        let columns = ((width / pitch).floor() as usize).max(1);
        let contents = self.service.view_model().current_contents();
        let count = contents.as_ref().map_or(0, |c| c.item_count());
        let selected = self.service.view_model().list_selection();
        let range = self.browser.update(cx, |b, _| {
            b.list_width = width;
            b.columns = columns;
            if b.reveal {
                b.reveal = false;
                let y = (selected.unwrap_or(0) / columns) as f32 * pitch;
                b.offset = b.offset.min(y).max(y + pitch - height);
            }
            visible(count, columns, height, pitch, &mut b.offset)
        });
        let grid_layout = GridLayout {
            columns,
            pitch,
            drawn: (width - 12.).clamp(1., edge as f32),
            request_edge: layout::thumbnail_request(edge as f32, window.scale_factor()),
            gutter: ((width - columns as f32 * pitch) / 2.).max(0.),
            inset: pixhive_application::settings::THUMBNAIL_GAP as f32 / 2.,
            offset: self.browser.read(cx).offset,
        };
        let mut grid = div()
            .absolute()
            .left(px(split))
            .top(px(top))
            .right_0()
            .bottom_0()
            .overflow_hidden()
            .on_scroll(cx.listener(|v, e: &ScrollEvent, _, cx| {
                if v.menu.is_some() {
                    return;
                }
                if !v.service.view_model().is_picking()
                    && let Some(steps) = v.thumbnail_wheel_steps(e, cx)
                {
                    if steps != 0 {
                        v.step_thumbnails(steps, cx);
                    }
                    cx.stop_propagation();
                    cx.notify();
                    return;
                }
                let delta = f32::from(e.delta.pixel_delta(px(44.)).y);
                v.browser.update(cx, |b, _| b.offset -= delta);
                v.mark_scroll_active(cx);
                cx.notify();
            }));
        let scrolling = self.browser.read(cx).scroll_active;
        let mut image_wanted = Vec::new();
        if let Some(c) = contents {
            if count == 0 {
                grid = grid.child(self.empty_list_message(c.error.clone()));
            }
            for i in range {
                if let Some(tile) = self.thumbnail_tile(
                    &c,
                    i,
                    selected == Some(i),
                    &grid_layout,
                    scrolling,
                    &mut image_wanted,
                    cx,
                ) {
                    grid = grid.child(tile);
                }
            }
        }
        let (keep, missing) = self.image_cache.update(cx, |cache, _| {
            cache.prepare(&image_wanted, &[], |image| {
                let _ = window.drop_image(image);
            })
        });
        if !scrolling {
            self.service.request_images(&keep, &image_wanted, missing);
        }
        if let Some(e) = self.service.view_model().error()
            && self.service.view_model().tab_count() > 0
        {
            grid = grid.child(
                div()
                    .absolute()
                    .bottom_0()
                    .bg(rgb(theme::BG_ERROR))
                    .child(e),
            );
        }
        pane = pane.child(grid);
        self.service.remember_offset(self.browser.read(cx).offset);
        pane
    }
    fn empty_list_message(&self, error: Option<String>) -> Div {
        let message = if let Some(error) = error {
            div()
                .text_size(px(14.))
                .text_color(rgb(theme::TEXT_WARM))
                .child(error)
        } else if self.service.view_model().favorites_list() {
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(6.))
                .child(
                    div()
                        .text_size(px(14.))
                        .text_color(rgb(theme::TEXT_WARM))
                        .child("お気に入りはありません"),
                )
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(rgb(theme::TEXT_MUTED))
                        .child("左上の ☆ またはフォルダの右クリックで追加"),
                )
        } else if self.service.view_model().opened_list() {
            div()
                .text_size(px(14.))
                .text_color(rgb(theme::TEXT_WARM))
                .child("フォルダはありません")
        } else {
            div()
                .text_size(px(14.))
                .text_color(rgb(theme::TEXT_WARM))
                .child("空のフォルダ")
        };
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .child(message)
    }
    #[expect(
        clippy::too_many_arguments,
        reason = "Passing grid layout, scroll state, and wanted request collector keeps browse flat"
    )]
    #[expect(
        clippy::too_many_lines,
        reason = "サムネイル1タイル分の GPUI 組み立てと選択・操作イベント登録をまとめている"
    )]
    fn thumbnail_tile(
        &mut self,
        c: &FolderContents,
        i: usize,
        is_selected: bool,
        grid: &GridLayout,
        scrolling: bool,
        image_wanted: &mut Vec<ImageRequest>,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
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
            .left(px(grid.gutter
                + (i % grid.columns) as f32 * grid.pitch
                + grid.inset))
            .top(px(
                (i / grid.columns) as f32 * grid.pitch + grid.inset - grid.offset
            ))
            .size(px(grid.drawn))
            .border_1()
            .rounded_sm()
            .bg(rgb(theme::BG_NAV_OPENED))
            .border_color(rgb(if is_selected { 0xc9b8a8 } else { 0x242424 }))
            .hover(|d| d.border_color(rgb(theme::BORDER_THUMB_HOVER)))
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
            let cover = self.service.view_model().cover_image(&folder).map(|path| {
                self.image_cache.read(cx).resolve(&self.service.request(
                    path,
                    grid.request_edge,
                    grid.request_edge,
                ))
            });
            if !scrolling && cover.is_none() {
                self.service.request_cover(folder);
            }
            let mut preview = div().relative().flex_1().w_full();
            if let Some(request) = &cover
                && let Some(image) = self.image_cache.read(cx).get(request)
            {
                let cover_edge = (grid.drawn - 40.).max(1.);
                let rect = layout::rects(
                    cover_edge,
                    cover_edge,
                    &[self.image_cache.read(cx).ratio(request).unwrap_or(1.)],
                )[0];
                preview = preview.child(
                    img(image)
                        .absolute()
                        .left(px(rect[0]))
                        .top(px(rect[1]))
                        .w(px(rect[2]))
                        .h(px(rect[3]))
                        .object_fit(ObjectFit::Contain),
                );
            }
            let body = tile
                .flex()
                .flex_col()
                .overflow_hidden()
                .child(preview)
                .child(
                    div()
                        .h(px(28.))
                        .w_full()
                        .flex()
                        .items_center()
                        .gap_1()
                        .px_1()
                        .child(sidebar::folder_icon(false, false))
                        .child(div().flex_1().truncate().child(label)),
                );
            if let Some(request) =
                cover.filter(|request| !self.image_cache.read(cx).failed(request))
            {
                image_wanted.push(request);
            }
            return Some(body.into_any_element());
        }
        if let Some(index) = c.document_index(i) {
            let label = c.documents[index]
                .file_name()
                .unwrap_or(c.documents[index].as_os_str())
                .to_string_lossy()
                .into_owned();
            return Some(
                tile.flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .overflow_hidden()
                    .gap_3()
                    .px_2()
                    .child(sidebar::document_icon())
                    .child(div().w_full().text_center().truncate().child(label))
                    .into_any_element(),
            );
        }
        if let Some(index) = c.media_index(i) {
            let label = c.media[index]
                .file_name()
                .unwrap_or(c.media[index].as_os_str())
                .to_string_lossy()
                .into_owned();
            return Some(
                tile.flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .overflow_hidden()
                    .gap_3()
                    .px_2()
                    .child(sidebar::media_icon())
                    .child(div().w_full().text_center().truncate().child(label))
                    .into_any_element(),
            );
        }
        let index = c.image_index(i)?;
        let r = self.image_cache.read(cx).resolve(&self.service.request(
            c.images[index].path.clone(),
            grid.request_edge,
            grid.request_edge,
        ));
        if let Some(image) = self.image_cache.read(cx).get(&r) {
            let image_edge = (grid.drawn - 2.).max(1.);
            let rect = layout::rects(
                image_edge,
                image_edge,
                &[self.image_cache.read(cx).ratio(&r).unwrap_or(1.)],
            )[0];
            tile = tile.overflow_hidden().child(
                img(image)
                    .absolute()
                    .left(px(rect[0]))
                    .top(px(rect[1]))
                    .w(px(rect[2]))
                    .h(px(rect[3]))
                    .object_fit(ObjectFit::Contain),
            );
        } else if self.image_cache.read(cx).failed(&r) {
            tile = tile.child("×");
        }
        image_wanted.push(r);
        Some(tile.into_any_element())
    }
    fn open_list_menu(&mut self, index: usize, position: Point<Pixels>, cx: &mut Context<Self>) {
        if self.service.view_model().is_picking() {
            return;
        }
        let Some(contents) = self.service.view_model().current_contents() else {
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
        assert_eq!(visible(100, 4, 180., 172., &mut y), 0..12);
        y = 9999.;
        assert_eq!(visible(10, 4, 172., 172., &mut y), 8..10);
        assert_eq!(visible(10, 6, 400., 172., &mut y), 0..10);
        assert_eq!(y, 0.);
        y = 332.;
        assert_eq!(visible(10, 2, 332., 332., &mut y), 2..4);
    }
}
