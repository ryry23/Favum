mod state;

use super::*;
use favum_application::{browsing::FolderContents, loading::ImageRequest};
pub(crate) use state::Browser;
use state::{GridLayout, empty_list_message, visible};
use std::path::PathBuf;

const SCROLL_SETTLE_MS: u64 = 50;

struct TileItem {
    index: usize,
    is_selected: bool,
}

fn tile_shell(index: usize, grid: &GridLayout, is_selected: bool) -> Stateful<Div> {
    div()
        .id(("thumbnail", index))
        .absolute()
        .left(px(grid.gutter
            + (index % grid.columns) as f32 * grid.pitch
            + grid.inset))
        .top(px(
            (index / grid.columns) as f32 * grid.pitch + grid.inset - grid.offset
        ))
        .size(px(grid.drawn))
        .border_1()
        .rounded(px(theme::RADIUS_THUMB))
        .bg(rgb(if is_selected {
            theme::bg_sidebar()
        } else {
            theme::bg_list()
        }))
        .border_color(rgb(if is_selected {
            theme::sand()
        } else {
            theme::border_thumb_idle()
        }))
        .hover(move |d| {
            d.bg(rgb(theme::bg_sidebar()))
                .border_color(rgb(if is_selected {
                    theme::sand()
                } else {
                    theme::border_thumb_hover()
                }))
        })
        .cursor_pointer()
}

fn card_tile(tile: Stateful<Div>, is_selected: bool) -> Stateful<Div> {
    tile.bg(rgb(theme::bg_home_card()))
        .border_color(rgb(if is_selected {
            theme::sand()
        } else {
            theme::border_home_card()
        }))
}

fn icon_tile(
    tile: Stateful<Div>,
    is_selected: bool,
    icon: AnyElement,
    path: &std::path::Path,
) -> AnyElement {
    let (stem, ext) = ui::file_name_parts(path);
    folder_card::decorate_icon_card(card_tile(tile, is_selected), icon, stem, ext)
        .into_any_element()
}

fn collect_overscan(
    service: &ViewerService,
    c: &FolderContents,
    range: &std::ops::Range<usize>,
    count: usize,
    grid_layout: &GridLayout,
) -> Vec<ImageRequest> {
    let mut overscan = Vec::new();
    let start = range.start.saturating_sub(grid_layout.columns);
    let end = (range.end + grid_layout.columns).min(count);
    for i in start..end {
        if range.contains(&i) {
            continue;
        }
        if let Some(image_idx) = c.image_index(i)
            && let Some(img) = c.images.get(image_idx)
        {
            overscan.push(service.request(
                img.path.clone(),
                grid_layout.request_edge,
                grid_layout.request_edge,
            ));
        }
    }
    overscan
}

fn list_error_banner(error: String) -> Div {
    div()
        .absolute()
        .bottom(px(8.))
        .left(px(8.))
        .px_3()
        .py_1()
        .rounded(px(theme::RADIUS_SM))
        .bg(rgb(theme::bg_error()))
        .text_color(rgb(theme::text_white()))
        .text_sm()
        .child(error)
}

impl Viewer {
    fn sync_browser_generation(&mut self, cx: &mut Context<Self>) {
        let generation = self.service.view_model().generation();
        let (restore_offset, restore_reveal) = self.service.view_model().restore_position();
        self.browser.update(cx, |b, _| {
            if b.generation != Some(generation) {
                b.generation = Some(generation);
                (b.offset, b.reveal) = (restore_offset, restore_reveal);
                b.reveal_tree = true;
                b.scroll_active = false;
                b.scroll_token = b.scroll_token.wrapping_add(1);
                b.hovered = None;
            }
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
                    }
                    cx.stop_propagation();
                    cx.notify();
                    return;
                }
                let delta = f32::from(e.delta.pixel_delta(px(44.)).y);
                let prev_offset = v.browser.read(cx).offset;
                v.browser.update(cx, |b, _| b.offset -= delta);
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
            let height = (h - title_bar::HEIGHT).max(0.);
            return pane.child(
                div()
                    .absolute()
                    .left(px(split))
                    .top(px(title_bar::HEIGHT))
                    .right_0()
                    .bottom_0()
                    .overflow_hidden()
                    .child(self.render_home(split, width, height, window, cx)),
            );
        }
        let (top, crumb) = self.browser_breadcrumb(split, width, cx);
        pane = pane.children(crumb);
        let height = (h - top).max(0.);
        let edge = self.service.view_model().thumbnail_edge();
        let pitch = favum_application::settings::thumbnail_pitch(edge);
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
            drawn: (width - favum_application::settings::THUMBNAIL_GAP as f32)
                .clamp(1., edge as f32),
            request_edge: layout::thumbnail_request(edge as f32, window.scale_factor()),
            gutter: ((width - columns as f32 * pitch) / 2.).max(0.),
            inset: favum_application::settings::THUMBNAIL_GAP as f32 / 2.,
            offset: self.browser.read(cx).offset,
        };
        let generation = self.browser.read(cx).generation.unwrap_or(0);
        let mut grid = self.browser_grid_frame(split, top, generation, cx);
        let scrolling = self.browser.read(cx).scroll_active;
        let mut image_wanted = Vec::new();
        let mut overscan = Vec::new();
        if let Some(c) = contents {
            overscan = collect_overscan(&self.service, &c, &range, count, &grid_layout);
            if count == 0 {
                grid = grid.child(empty_list_message(c.error.clone()));
            }
            for i in range {
                if let Some(tile) = self.thumbnail_tile(
                    &c,
                    TileItem {
                        index: i,
                        is_selected: selected == Some(i),
                    },
                    &grid_layout,
                    &mut image_wanted,
                    cx,
                ) {
                    grid = grid.child(tile);
                }
            }
        }
        let mut drop_count = 0usize;
        let mut drop_ms = 0.0f64;
        let track_drop = perf::enabled();
        let (keep, mut missing) = self.image_cache.update(cx, |cache, _| {
            cache.prepare(&image_wanted, &overscan, |image| {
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
        if scrolling {
            missing.retain(|r| image_wanted.contains(r));
        }
        self.service.request_images(&keep, &image_wanted, missing);
        if let Some(e) = self.service.view_model().error()
            && self.service.view_model().tab_count() > 0
        {
            grid = grid.child(list_error_banner(e));
        }
        pane = pane.child(grid);
        self.service.remember_offset(self.browser.read(cx).offset);
        pane
    }
    fn tile_with_events(
        &self,
        i: usize,
        grid: &GridLayout,
        is_selected: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        tile_shell(i, grid, is_selected)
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
            .on_click(cx.listener(move |v, _, _, cx| {
                cx.stop_propagation();
                v.command(ViewerCommand::OpenItem(i), cx);
            }))
    }
    fn folder_tile(
        &mut self,
        tile: Stateful<Div>,
        folder: PathBuf,
        item: &TileItem,
        request_edge: u32,
        image_wanted: &mut Vec<ImageRequest>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let label = ui::file_name_label(&folder);
        let cover = self.service.view_model().cover_image(&folder).map(|path| {
            self.image_cache.read(cx).resolve(&self.service.request(
                path,
                request_edge,
                request_edge,
            ))
        });
        if cover.is_none() {
            self.service.request_cover(folder);
        }
        let image = cover
            .as_ref()
            .and_then(|req| self.image_cache.read(cx).get(req));
        let body = folder_card::decorate(
            card_tile(tile, item.is_selected),
            folder_card::FolderCard {
                image,
                title: label,
                subtitle: None,
                show_folder_icon: true,
            },
        );
        if let Some(request) = cover {
            image_wanted.push(request);
        }
        body.into_any_element()
    }
    fn image_tile(
        &self,
        mut tile: Stateful<Div>,
        path: PathBuf,
        item: &TileItem,
        grid: &GridLayout,
        image_wanted: &mut Vec<ImageRequest>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let index = item.index;
        let hovered = self.browser.read(cx).hovered == Some(index);
        let cache = self.image_cache.read(cx);
        let r = cache.resolve(&self.service.request(
            path.clone(),
            grid.request_edge,
            grid.request_edge,
        ));
        tile = tile
            .overflow_hidden()
            .on_hover(cx.listener(move |v, over: &bool, _, cx| {
                let changed = v.browser.update(cx, |b, _| {
                    let next = if *over {
                        Some(index)
                    } else if b.hovered == Some(index) {
                        None
                    } else {
                        return false;
                    };
                    if b.hovered == next {
                        false
                    } else {
                        b.hovered = next;
                        true
                    }
                });
                if changed {
                    cx.notify();
                }
            }));
        if let Some(image) = cache.get(&r) {
            let image_edge = (grid.drawn - 2.).max(1.);
            let rect = layout::rects(image_edge, image_edge, &[cache.ratio(&r).unwrap_or(1.)])[0];
            tile = tile.child(
                img(image)
                    .absolute()
                    .left(px(rect[0]))
                    .top(px(rect[1]))
                    .w(px(rect[2]))
                    .h(px(rect[3]))
                    .rounded(px(theme::RADIUS_THUMB))
                    .object_fit(ObjectFit::Contain),
            );
        } else if cache.failed(&r) {
            tile = tile.child(
                div()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(18.))
                    .text_color(rgb(theme::text_muted()))
                    .child("×"),
            );
        }
        if hovered {
            let (stem, ext) = ui::file_name_parts(&path);
            let compact = grid.drawn <= 112.;
            tile = tile.child(folder_card::image_label_overlay(stem, ext, compact));
        }
        image_wanted.push(r);
        tile.into_any_element()
    }
    fn executable_tile(
        &self,
        path: PathBuf,
        item: &TileItem,
        grid: &GridLayout,
        image_wanted: &mut Vec<ImageRequest>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let i = item.index;
        let launch_path = path.clone();
        let tile = tile_shell(i, grid, item.is_selected)
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |v, event: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    v.open_list_menu(i, event.position, cx);
                }),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |v, event: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    if event.click_count == 2 {
                        v.command(ViewerCommand::LaunchExecutable(launch_path.clone()), cx);
                    } else {
                        v.command(ViewerCommand::SelectItem(i), cx);
                    }
                }),
            );
        let cache = self.image_cache.read(cx);
        let req = cache.resolve(&self.service.request(
            path.clone(),
            grid.request_edge,
            grid.request_edge,
        ));
        let icon = if let Some(image) = cache.get(&req) {
            let icon_edge = (grid.drawn * 0.5).clamp(32., 96.);
            img(image)
                .flex_none()
                .w(px(icon_edge))
                .h(px(icon_edge))
                .object_fit(ObjectFit::Contain)
                .into_any_element()
        } else {
            icons::executable_icon().into_any_element()
        };
        image_wanted.push(req);
        icon_tile(tile, item.is_selected, icon, &path)
    }
    fn thumbnail_tile(
        &mut self,
        c: &FolderContents,
        item: TileItem,
        grid: &GridLayout,
        image_wanted: &mut Vec<ImageRequest>,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let TileItem {
            index: i,
            is_selected,
            ..
        } = item;
        if let Some(index) = c.executable_index(i) {
            return Some(self.executable_tile(
                c.executables[index].clone(),
                &item,
                grid,
                image_wanted,
                cx,
            ));
        }
        let tile = self.tile_with_events(i, grid, is_selected, cx);
        if let Some(folder) = c.folders.get(i).cloned() {
            return Some(self.folder_tile(
                tile,
                folder,
                &item,
                grid.request_edge,
                image_wanted,
                cx,
            ));
        }
        if let Some(index) = c.document_index(i) {
            return Some(icon_tile(
                tile,
                is_selected,
                icons::document_icon().into_any_element(),
                &c.documents[index],
            ));
        }
        if let Some(index) = c.media_index(i) {
            return Some(icon_tile(
                tile,
                is_selected,
                icons::media_icon().into_any_element(),
                &c.media[index],
            ));
        }
        let index = c.image_index(i)?;
        Some(self.image_tile(
            tile,
            c.images[index].path.clone(),
            &item,
            grid,
            image_wanted,
            cx,
        ))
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
        if contents.executable_index(index).is_some() {
            self.menu = Some(menus::Popup::list_executable(position, path));
        } else {
            let file = contents.folders.get(index).is_none();
            self.menu = Some(menus::Popup::list(position, index, path, file));
        }
        self.submenu_open = false;
        cx.notify();
    }
}
