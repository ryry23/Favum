use super::super::*;
use super::state::GridLayout;
use favum_application::{browsing::FolderContents, loading::ImageRequest};
use std::path::PathBuf;
pub(super) struct TileItem {
    pub(super) index: usize,
    pub(super) is_selected: bool,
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

pub(super) fn collect_overscan(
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
        let path = c
            .image_index(i)
            .and_then(|idx| c.images.get(idx).map(|img| &img.path))
            .or_else(|| c.media_index(i).and_then(|idx| c.media.get(idx)));
        if let Some(path) = path {
            overscan.push(service.request(
                path.clone(),
                grid_layout.request_edge,
                grid_layout.request_edge,
            ));
        }
    }
    overscan
}

pub(super) fn list_error_banner(error: String, cx: &mut Context<Viewer>) -> Stateful<Div> {
    div()
        .id("list-error-banner")
        .absolute()
        .bottom(px(8.))
        .left(px(8.))
        .px_3()
        .py_1()
        .flex()
        .items_center()
        .gap_2()
        .rounded(px(theme::RADIUS_SM))
        .bg(rgb(theme::bg_error()))
        .text_color(rgb(theme::text_white()))
        .text_sm()
        .cursor_pointer()
        .hover(|s| s.opacity(0.9))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|v, _, _, cx| {
                cx.stop_propagation();
                v.command(ViewerCommand::DismissError, cx);
            }),
        )
        .child(error)
        .child(
            div()
                .flex_none()
                .font_family(theme::FONT_ICON)
                .text_size(px(theme::TEXT_SIZE_XS))
                .opacity(0.8)
                .child(theme::ICON_CLOSE),
        )
}

impl Viewer {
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
        let cache = self.image_cache.read(cx);
        let cover = self.service.view_model().cover_image(&folder).map(|path| {
            cache.resolve(
                &self
                    .service
                    .request(path.to_path_buf(), request_edge, request_edge),
            )
        });
        if cover.is_none() {
            self.service.request_cover(folder);
        }
        let image = cover.as_ref().and_then(|req| cache.get(req));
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
        let hovered = self.browser.read(cx).is_hovered(index);
        let cache = self.image_cache.read(cx);
        let r = cache.resolve(&self.service.request(
            path.clone(),
            grid.request_edge,
            grid.request_edge,
        ));
        tile = tile
            .overflow_hidden()
            .on_hover(cx.listener(move |v, over: &bool, _, cx| {
                let changed = v.browser.update(cx, |b, _| b.set_hovered(index, *over));
                if changed {
                    cx.notify();
                }
            }));
        if let Some(image) = cache.get(&r) {
            let image_edge = (grid.drawn - 2.).max(1.);
            if let Some(rect) =
                layout::fit_rect(image_edge, image_edge, cache.ratio(&r).unwrap_or(1.))
            {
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
            }
        } else if cache.failed(&r) {
            tile = tile.child(
                div()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .font_family(theme::FONT_ICON)
                    .text_size(px(theme::TEXT_SIZE_LG))
                    .text_color(rgb(theme::text_muted()))
                    .child(theme::ICON_WARNING),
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
    fn media_tile(
        &self,
        tile: Stateful<Div>,
        path: PathBuf,
        item: &TileItem,
        grid: &GridLayout,
        image_wanted: &mut Vec<ImageRequest>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let icon = if favum_domain::media::is_audio(&path) || favum_domain::media::is_video(&path) {
            let cache = self.image_cache.read(cx);
            let req = cache.resolve(&self.service.request(
                path.clone(),
                grid.request_edge,
                grid.request_edge,
            ));
            let content = if let Some(image) = cache.get(&req) {
                img(image)
                    .size_full()
                    .rounded(px(theme::RADIUS_THUMB))
                    .object_fit(ObjectFit::Contain)
                    .into_any_element()
            } else {
                icons::media_icon().into_any_element()
            };
            image_wanted.push(req);
            content
        } else {
            icons::media_icon().into_any_element()
        };
        icon_tile(tile, item.is_selected, icon, &path)
    }
    pub(super) fn thumbnail_tile(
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
            return Some(self.media_tile(
                tile,
                c.media[index].clone(),
                &item,
                grid,
                image_wanted,
                cx,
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
    pub(super) fn open_list_menu(
        &mut self,
        index: usize,
        position: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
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
