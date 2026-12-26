pub(crate) mod list_row;
mod state;
mod tile;

use super::*;
pub(crate) use state::Browser;
use state::{GridLayout, SCROLLBAR_MARGIN, SCROLLBAR_WIDTH, ScrollbarMetrics, empty_list_message};
use tile::{TileItem, collect_overscan, list_error_banner};

const SCROLL_SETTLE_MS: u64 = 50;

impl Viewer {
    fn sync_browser_generation(&mut self, cx: &mut Context<Self>) {
        let generation = self.service.view_model().generation();
        let (restore_offset, restore_reveal) = self.service.view_model().restore_position();
        self.browser.update(cx, |b, _| {
            b.sync_generation(generation, restore_offset, restore_reveal)
        });
    }

    fn browser_breadcrumb(
        &self,
        split: f32,
        width: f32,
        cx: &mut Context<Self>,
    ) -> (f32, Option<Div>) {
        let Some(segments) = breadcrumb::breadcrumb_segments(&self.service) else {
            return (title_bar::HEIGHT, None);
        };
        let bookmarked = segments
            .last()
            .is_some_and(|s| self.service.view_model().is_bookmarked(&s.path));
        let view_style = self.service.view_model().list_view_style();
        let bar = div()
            .absolute()
            .left(px(split))
            .top(px(title_bar::HEIGHT))
            .right_0()
            .h(px(breadcrumb::HEIGHT))
            .child(breadcrumb::render_breadcrumb(
                breadcrumb::BreadcrumbProps {
                    segments: &segments,
                    width,
                    bookmarked,
                    disabled: self.service.view_model().is_picking(),
                },
                view_style,
                cx,
            ));
        (title_bar::HEIGHT + breadcrumb::HEIGHT, Some(bar))
    }

    fn browser_grid_frame(
        &self,
        split: f32,
        top: f32,
        generation: u64,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        div()
            .id(("browser-grid", generation))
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
                        cx.notify();
                    }
                    cx.stop_propagation();
                    return;
                }
                let delta = f32::from(e.delta.pixel_delta(px(44.)).y);
                let prev_offset = v.browser.update(cx, |b, _| b.scroll_offset(delta));
                if perf::enabled() {
                    let precise = matches!(e.delta, ScrollDelta::Pixels(_));
                    perf::write_fields(|| {
                        format!(
                            r#""kind":"list_scroll","delta":{delta:.2},"offset":{prev_offset:.1},"precise":{precise}"#
                        )
                    });
                }
                v.mark_scroll_active(cx);
                cx.notify();
            }))
    }

    pub(super) fn mark_scroll_active(&mut self, cx: &mut Context<Self>) {
        let token = self.browser.update(cx, |b, _| b.begin_scroll());
        let browser = self.browser.clone();
        cx.spawn(async move |view, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(SCROLL_SETTLE_MS))
                .await;
            let settled = browser.update(cx, |b, _| b.settle_scroll(token));
            if settled {
                let _ = view.update(cx, |_, cx| cx.notify());
            }
        })
        .detach();
    }
    fn browse_home_frame(
        &mut self,
        split: f32,
        width: f32,
        h: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let height = (h - title_bar::HEIGHT).max(0.);
        div()
            .absolute()
            .left(px(split))
            .top(px(title_bar::HEIGHT))
            .right_0()
            .bottom_0()
            .overflow_hidden()
            .child(self.render_home(split, width, height, window, cx))
    }

    pub(super) fn browse(
        &mut self,
        w: f32,
        h: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut pane = div().size_full().text_sm();
        if !self.service.view_model().state().viewing {
            pane = pane.bg(rgb(theme::bg_list()));
        }
        self.sync_browser_generation(cx);
        let mut split = 0.;
        if let Some((tree, divider, next_split)) = self.nav_tree_panel(w, h, cx) {
            pane = pane.child(tree).child(divider);
            split = next_split;
        }
        if self.service.view_model().state().viewing {
            return pane;
        }
        let width = (w - split).max(1.);
        if self.service.view_model().is_home() {
            return pane.child(self.browse_home_frame(split, width, h, window, cx));
        }
        let (crumb_top, crumb) = self.browser_breadcrumb(split, width, cx);
        pane = pane.children(crumb);
        let style = self.service.view_model().list_view_style();
        let is_list = style == favum_domain::viewing::ListViewStyle::List;
        let edge = if is_list {
            self.service.view_model().list_row_edge()
        } else {
            self.service.view_model().thumbnail_edge()
        };
        let (list_thumb, list_row_height, list_pitch) = list_row::row_metrics(edge);
        let (list_name_font, list_sub_font, _) = list_row::row_font_sizes(edge);
        let col_content_width = list_row::col_content_width(width);
        let top = if is_list {
            let cols = self.browser.read(cx).col_widths(col_content_width);
            pane =
                pane.child(self.list_header(split, crumb_top, cols, col_content_width, edge, cx));
            crumb_top + list_row::HEADER_HEIGHT
        } else {
            crumb_top
        };
        let height = (h - top).max(0.);
        let (pitch, columns) = if is_list {
            (list_pitch, 1)
        } else {
            let pitch = favum_application::settings::thumbnail_pitch(edge);
            (pitch, ((width / pitch).floor() as usize).max(1))
        };
        let contents = self.service.view_model().current_contents();
        let count = contents.as_ref().map_or(0, |c| c.item_count());
        let selected = self.service.view_model().list_selection();
        let range = self.browser.update(cx, |b, _| {
            b.prepare_visible(width, height, columns, pitch, count, selected)
        });
        let total_height = count.div_ceil(columns) as f32 * pitch;
        let scrollbar = self
            .browser
            .update(cx, |b, _| b.update_scrollbar(total_height, height, top));
        let request_edge = if is_list {
            layout::thumbnail_request(list_thumb.max(96.), window.scale_factor())
        } else {
            layout::thumbnail_request(edge as f32, window.scale_factor())
        };
        let grid_layout = GridLayout {
            columns,
            pitch,
            drawn: (width - favum_application::settings::THUMBNAIL_GAP as f32)
                .clamp(1., edge as f32),
            request_edge,
            gutter: ((width - columns as f32 * pitch) / 2.).max(0.),
            inset: favum_application::settings::THUMBNAIL_GAP as f32 / 2.,
            offset: self.browser.read(cx).offset(),
        };
        let generation = self.browser.read(cx).generation();
        let mut grid = self.browser_grid_frame(split, top, generation, cx);
        let scrolling = self.browser.read(cx).scroll_active();
        let mut image_wanted = Vec::with_capacity(range.len());
        let mut overscan = Vec::new();
        if let Some(c) = contents {
            overscan = collect_overscan(&self.service, &c, &range, count, &grid_layout);
            if count == 0 {
                grid = grid.child(empty_list_message(c.error.clone()));
            }
            let row_layout = is_list.then(|| list_row::ListRowLayout {
                width,
                offset: grid_layout.offset,
                thumb: list_thumb,
                row_height: list_row_height,
                pitch: list_pitch,
                name_font: list_name_font,
                sub_font: list_sub_font,
                request_edge,
                cols: self.browser.read(cx).col_widths(col_content_width),
            });
            for i in range {
                let item = TileItem {
                    index: i,
                    is_selected: selected == Some(i),
                };
                let element = match &row_layout {
                    Some(layout) => self.list_row_item(&c, item, layout, &mut image_wanted, cx),
                    None => self.thumbnail_tile(&c, item, &grid_layout, &mut image_wanted, cx),
                };
                if let Some(el) = element {
                    grid = grid.child(el);
                }
            }
        }
        self.sync_and_drop_list_images(&image_wanted, &overscan, scrolling, window, cx);
        if let Some(e) = self.service.view_model().error_ref()
            && self.service.view_model().tab_count() > 0
        {
            grid = grid.child(list_error_banner(text::error_message(e), cx));
        }
        pane = pane.child(grid);
        if let Some(sb) = scrollbar {
            let dragging = self.browser.read(cx).is_dragging_scrollbar();
            pane = pane.child(self.browser_scrollbar_track(sb, generation, cx));
            pane = pane.child(self.browser_scrollbar_thumb(sb, generation, dragging, cx));
        }
        self.service.remember_offset(self.browser.read(cx).offset());
        pane
    }

    fn browser_scrollbar_track(
        &self,
        sb: ScrollbarMetrics,
        generation: u64,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        div()
            .id(("browser-scrollbar-track", generation))
            .absolute()
            .right(px(SCROLLBAR_MARGIN))
            .top(px(sb.track_y))
            .w(px(SCROLLBAR_WIDTH))
            .h(px(sb.track_h))
            .rounded(px(SCROLLBAR_WIDTH / 2.))
            .bg(rgb(theme::bg_scrollbar_track()))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|v, e: &MouseDownEvent, _, cx| {
                    let y = f32::from(e.position.y);
                    if v.browser
                        .update(cx, |b, _| b.start_scrollbar_drag(y, false))
                    {
                        v.mark_scroll_active(cx);
                        cx.stop_propagation();
                        cx.notify();
                    }
                }),
            )
    }

    fn browser_scrollbar_thumb(
        &self,
        sb: ScrollbarMetrics,
        generation: u64,
        dragging: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let color = if dragging {
            theme::bg_scrollbar_thumb_active()
        } else {
            theme::bg_scrollbar_thumb()
        };
        let hover_color = if dragging {
            theme::bg_scrollbar_thumb_active()
        } else {
            theme::bg_scrollbar_thumb_hover()
        };
        div()
            .id(("browser-scrollbar-thumb", generation))
            .absolute()
            .right(px(SCROLLBAR_MARGIN))
            .top(px(sb.thumb_y))
            .w(px(SCROLLBAR_WIDTH))
            .h(px(sb.thumb_h))
            .rounded(px(SCROLLBAR_WIDTH / 2.))
            .bg(rgb(color))
            .hover(move |s| s.bg(rgb(hover_color)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|v, e: &MouseDownEvent, _, cx| {
                    let y = f32::from(e.position.y);
                    if v.browser.update(cx, |b, _| b.start_scrollbar_drag(y, true)) {
                        v.mark_scroll_active(cx);
                        cx.stop_propagation();
                        cx.notify();
                    }
                }),
            )
    }

    fn sync_and_drop_list_images(
        &mut self,
        image_wanted: &[favum_application::loading::ImageRequest],
        overscan: &[favum_application::loading::ImageRequest],
        scrolling: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut drop_count = 0usize;
        let mut drop_ms = 0.0f64;
        let track_drop = perf::enabled();
        let (keep, mut missing) = self.image_cache.update(cx, |cache, _| {
            cache.prepare(image_wanted, overscan, |image| {
                let start = track_drop.then(Instant::now);
                let _ = window.drop_image(image);
                if let Some(start) = start {
                    drop_count += 1;
                    drop_ms += perf::ms(start.elapsed());
                }
            })
        });
        if track_drop && drop_count > 0 && (drop_ms >= 1.0 || drop_count >= 10) {
            perf::write_fields(|| {
                format!(
                    r#""kind":"image_drop","scope":"list","count":{drop_count},"drop_ms":{drop_ms:.3}"#
                )
            });
        }
        if scrolling && !missing.is_empty() {
            let wanted: std::collections::HashSet<&favum_application::loading::ImageRequest> =
                image_wanted.iter().collect();
            missing.retain(|r| wanted.contains(r));
        }
        self.service.request_images(&keep, image_wanted, missing);
    }
}
