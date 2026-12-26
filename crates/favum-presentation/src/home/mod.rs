mod state;

use super::*;
use state::{CARD_GAP, MAX_CONTENT_W, SIDE_PAD, section_heading};
pub(crate) use state::{HomeMove, HomeState};
use std::path::PathBuf;

#[derive(Clone, Copy)]
struct CardSize {
    edge: f32,
    request_edge: u32,
}

#[derive(Clone, Copy)]
struct SectionView {
    grid_top: f32,
    offset: f32,
    height: f32,
    content_w: f32,
}

#[derive(Clone, Copy)]
struct SectionFrame {
    top_pad: f32,
    library_top: f32,
    heading_h: f32,
    offset: f32,
    height: f32,
    content_w: f32,
    section_gap: f32,
}

fn section_height(count: usize, cols: usize, edge: f32, heading_h: f32) -> f32 {
    if count == 0 {
        return 0.;
    }
    let rows = count.div_ceil(cols);
    heading_h + rows as f32 * edge + rows.saturating_sub(1) as f32 * CARD_GAP
}

struct HomeCardProps {
    id: (&'static str, usize),
    edge: f32,
    dragging_self: bool,
    drop_target: bool,
    selected: bool,
}

fn home_card_shell(props: HomeCardProps) -> Stateful<Div> {
    let highlighted = props.drop_target || props.selected;
    div()
        .id(props.id)
        .flex_none()
        .w(px(props.edge))
        .h(px(props.edge))
        .rounded(px(theme::RADIUS_THUMB))
        .bg(rgb(theme::bg_home_card()))
        .border_1()
        .border_color(rgb(if highlighted {
            theme::sand()
        } else {
            theme::border_home_card()
        }))
        .hover(move |d| {
            d.bg(rgb(theme::bg_hover()))
                .border_color(rgb(if highlighted {
                    theme::sand()
                } else {
                    theme::border_thumb_hover()
                }))
        })
        .cursor_pointer()
        .when(props.dragging_self, |d| d.opacity(theme::OPACITY_DRAGGING))
}

impl Viewer {
    fn home_card_events(
        &self,
        mut card: Stateful<Div>,
        is_bookmark: bool,
        index: usize,
        path: PathBuf,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let open_path = path.clone();
        let bg_path = path.clone();
        let menu_path = path;
        card = card
            .on_mouse_down(
                MouseButton::Middle,
                cx.listener(move |v, _, _, cx| {
                    cx.stop_propagation();
                    let cmd = if is_bookmark {
                        ViewerCommand::BackgroundBookmark(bg_path.clone())
                    } else {
                        ViewerCommand::BackgroundLibrary(bg_path.clone())
                    };
                    v.command(cmd, cx);
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |v, event: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    if !v.service.view_model().is_picking() {
                        v.menu = Some(menus::Popup {
                            main_menu: false,
                            position: event.position,
                            target: Some(if is_bookmark {
                                menus::MenuTarget::Bookmark(menu_path.clone())
                            } else {
                                menus::MenuTarget::Library(menu_path.clone())
                            }),
                        });
                        v.submenu_open = false;
                        cx.notify();
                    }
                }),
            )
            .on_click(cx.listener(move |v, e: &ClickEvent, _, cx| {
                cx.stop_propagation();
                let suppressed = v.home.update(cx, |h, _| h.take_suppressed_click());
                if !suppressed && e.click_count() == 1 {
                    let cmd = if is_bookmark {
                        ViewerCommand::OpenBookmark(open_path.clone())
                    } else {
                        ViewerCommand::OpenLibrary(open_path.clone())
                    };
                    v.command(cmd, cx);
                }
            }));
        card = card.on_mouse_down(
            MouseButton::Left,
            cx.listener(move |v, e: &MouseDownEvent, _, cx| {
                if !v.service.view_model().is_picking() {
                    v.home.update(cx, |h, _| {
                        h.begin_drag(
                            is_bookmark,
                            index,
                            f32::from(e.position.x),
                            f32::from(e.position.y),
                        );
                    });
                }
            }),
        );
        card
    }

    fn home_card(
        &mut self,
        is_bookmark: bool,
        index: usize,
        path: PathBuf,
        size: CardSize,
        cover_wanted: &mut Vec<favum_application::loading::ImageRequest>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let CardSize { edge, request_edge } = size;
        let label = ui::file_name_label(&path);
        let parent_label = is_bookmark
            .then(|| {
                path.parent()
                    .and_then(|p| p.file_name())
                    .map(|n| n.to_string_lossy().into_owned())
                    .filter(|s| !s.is_empty())
            })
            .flatten();
        let cover = self
            .service
            .view_model()
            .cover_image(&path)
            .map(|img_path| {
                self.image_cache
                    .read(cx)
                    .resolve(&self.service.request_scoped(
                        img_path.to_path_buf(),
                        path.clone(),
                        request_edge,
                        request_edge,
                    ))
            });
        if cover.is_none() {
            self.service.request_cover(path.clone());
        }
        let image = cover
            .as_ref()
            .and_then(|req| self.image_cache.read(cx).get(req));
        if let Some(req) = cover {
            cover_wanted.push(req);
        }
        let home_state = self.home.read(cx);
        let dragging_self = home_state
            .drag
            .as_ref()
            .is_some_and(|d| d.moving && d.is_bookmark == is_bookmark && d.from == index);
        let drop_target = home_state.drag.as_ref().is_some_and(|d| {
            d.moving && d.is_bookmark == is_bookmark && d.target == Some(index) && d.from != index
        });
        let selected = home_state.is_selected(is_bookmark, index);
        let id = (
            if is_bookmark {
                "home-bookmark"
            } else {
                "home-library"
            },
            index,
        );
        let card = self.home_card_events(
            home_card_shell(HomeCardProps {
                id,
                edge,
                dragging_self,
                drop_target,
                selected,
            }),
            is_bookmark,
            index,
            path,
            cx,
        );
        folder_card::decorate(
            card,
            folder_card::FolderCard {
                image,
                title: label,
                subtitle: parent_label,
                show_folder_icon: false,
            },
        )
        .into_any_element()
    }

    fn home_columns(
        &mut self,
        bookmarks: Vec<PathBuf>,
        roots: Vec<PathBuf>,
        frame: SectionFrame,
        card_size: CardSize,
        cover_wanted: &mut Vec<favum_application::loading::ImageRequest>,
        cx: &mut Context<Self>,
    ) -> Div {
        let (has_bookmarks, has_roots) = (!bookmarks.is_empty(), !roots.is_empty());
        let mut column = div()
            .w(px(frame.content_w))
            .flex()
            .flex_col()
            .gap(px(frame.section_gap));
        if has_bookmarks {
            let view = SectionView {
                grid_top: frame.top_pad + frame.heading_h,
                offset: frame.offset,
                height: frame.height,
                content_w: frame.content_w,
            };
            column =
                column.child(self.home_section(true, bookmarks, view, card_size, cover_wanted, cx));
        }
        if has_bookmarks && has_roots {
            column = column.child(div().w_full().h(px(1.)).bg(rgb(theme::bg_home_divider())));
        }
        if has_roots {
            let view = SectionView {
                grid_top: frame.library_top + frame.heading_h,
                offset: frame.offset,
                height: frame.height,
                content_w: frame.content_w,
            };
            column =
                column.child(self.home_section(false, roots, view, card_size, cover_wanted, cx));
        }
        column
    }

    fn home_section(
        &mut self,
        is_bookmark: bool,
        paths: Vec<PathBuf>,
        view: SectionView,
        size: CardSize,
        cover_wanted: &mut Vec<favum_application::loading::ImageRequest>,
        cx: &mut Context<Self>,
    ) -> Div {
        let title = if is_bookmark {
            text::SECTION_BOOKMARKS
        } else {
            text::SECTION_LIBRARY
        };
        let count = paths.len();
        let cols = (((view.content_w + CARD_GAP) / (size.edge + CARD_GAP)).floor() as usize).max(1);
        let rows = count.div_ceil(cols);
        let row_pitch = size.edge + CARD_GAP;
        let vis_top = (view.offset - view.grid_top).max(0.);
        let vis_bottom = (view.offset + view.height - view.grid_top).max(0.);
        let first_row = ((vis_top / row_pitch).floor() as usize)
            .saturating_sub(1)
            .min(rows);
        let end_row = (((vis_bottom / row_pitch).ceil() as usize) + 1).min(rows);
        let first_idx = (first_row * cols).min(count);
        let end_idx = (end_row * cols).min(count);
        let top_spacer = first_row as f32 * row_pitch;
        let bottom_rows = rows.saturating_sub(end_row);
        let bottom_spacer = if bottom_rows > 0 {
            bottom_rows as f32 * size.edge + bottom_rows.saturating_sub(1) as f32 * CARD_GAP
        } else {
            0.
        };
        let mut cards = Vec::with_capacity(end_idx.saturating_sub(first_idx));
        for (i, path) in paths
            .into_iter()
            .enumerate()
            .skip(first_idx)
            .take(end_idx.saturating_sub(first_idx))
        {
            cards.push(self.home_card(is_bookmark, i, path, size, cover_wanted, cx));
        }

        let mut grid = div().w_full().flex().flex_col();
        if top_spacer > 0. {
            grid = grid.child(div().w_full().h(px(top_spacer)));
        }
        grid = grid.child(
            div()
                .w_full()
                .flex()
                .flex_wrap()
                .gap(px(CARD_GAP))
                .children(cards),
        );
        if bottom_spacer > 0. {
            grid = grid.child(div().w_full().h(px(bottom_spacer)));
        }

        div()
            .w_full()
            .flex()
            .flex_col()
            .child(section_heading(title))
            .child(grid)
    }

    fn render_empty_home(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let _ = self.image_cache.update(cx, |cache, _| {
            cache.prepare(&[], &[], |image| {
                let _ = window.drop_image(image);
            })
        });
        self.service.request_images(&[], &[], Vec::new());
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .text_sm()
            .text_color(rgb(theme::text_muted()))
            .child(text::HOME_EMPTY_HINT)
            .into_any_element()
    }

    pub(super) fn render_home(
        &mut self,
        split: f32,
        width: f32,
        height: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let bookmarks: Vec<_> = self.service.view_model().bookmarks().cloned().collect();
        let roots: Vec<_> = self.service.view_model().roots().cloned().collect();
        let scale = window.scale_factor();
        let edge = self.service.view_model().thumbnail_edge() as f32;
        let card_size = CardSize {
            edge,
            request_edge: layout::thumbnail_request(edge, scale),
        };

        let content_w = (width - SIDE_PAD * 2.).clamp(0., MAX_CONTENT_W);
        const TOP_PAD: f32 = 36.;
        const BOTTOM_PAD: f32 = 36.;
        const SECTION_GAP: f32 = 36.;
        let top_pad = TOP_PAD;
        let bottom_pad = BOTTOM_PAD;

        if bookmarks.is_empty() && roots.is_empty() {
            return self.render_empty_home(window, cx);
        }

        let (has_bookmarks, has_roots) = (!bookmarks.is_empty(), !roots.is_empty());
        let heading_h = state::SECTION_HEADING_H;
        let bookmark_count = bookmarks.len();
        let library_count = roots.len();
        let cols_est = (((content_w + CARD_GAP) / (edge + CARD_GAP)).floor() as usize).max(1);
        let bm_section_h = section_height(bookmark_count, cols_est, edge, heading_h);
        let divider_h = if has_bookmarks && has_roots {
            SECTION_GAP * 2. + 1.
        } else {
            0.
        };
        let lib_section_h = section_height(library_count, cols_est, edge, heading_h);
        let est_h = top_pad + bm_section_h + divider_h + lib_section_h + bottom_pad;
        let library_top = top_pad + bm_section_h + divider_h;
        let max_scroll = (est_h - height).max(0.);
        let content_left = split + ((width - content_w) / 2.).max(SIDE_PAD);
        let offset = self.home.update(cx, |h, _| {
            h.update_layout(state::HomeLayout {
                max_scroll,
                view_height: height,
                bookmark_cols: cols_est,
                bookmark_count,
                library_cols: cols_est,
                library_count,
                card_edge: edge,
                content_left,
                top_pad,
                library_top,
                heading_h,
            })
        });

        let mut cover_wanted = Vec::new();
        let column = self.home_columns(
            bookmarks,
            roots,
            SectionFrame {
                top_pad,
                library_top,
                heading_h,
                offset,
                height,
                content_w,
                section_gap: SECTION_GAP,
            },
            card_size,
            &mut cover_wanted,
            cx,
        );
        let (keep, missing) = self.image_cache.update(cx, |cache, _| {
            cache.prepare(&cover_wanted, &[], |image| {
                let _ = window.drop_image(image);
            })
        });
        self.service.request_images(&keep, &cover_wanted, missing);

        div()
            .id("home-scroll")
            .size_full()
            .relative()
            .overflow_hidden()
            .on_scroll(cx.listener(|v, e: &ScrollEvent, _, cx| {
                if v.menu.is_some() {
                    return;
                }
                let delta = f32::from(e.delta.pixel_delta(px(44.)).y);
                if v.home.update(cx, |h, _| h.scroll(delta)) {
                    cx.notify();
                }
            }))
            .child(
                div()
                    .absolute()
                    .top(px(top_pad - offset))
                    .left_0()
                    .right_0()
                    .pb(px(bottom_pad))
                    .flex()
                    .flex_col()
                    .items_center()
                    .px(px(SIDE_PAD))
                    .child(column),
            )
            .into_any_element()
    }
}
