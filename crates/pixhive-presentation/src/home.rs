use super::*;
use pixhive_application::viewing::NavGroup;
use std::path::PathBuf;

const CARD_W: f32 = 200.;
const CARD_H: f32 = 125.;
const CARD_GAP: f32 = 12.;
const DRAG_THRESHOLD: f32 = 5.;
const INDICATOR_W: f32 = 96.;
const INDICATOR_H: f32 = 3.;
const MAX_CONTENT_W: f32 = 1200.;
const SIDE_PAD: f32 = 32.;
const INERTIA_DECAY: f32 = 0.88;
const INERTIA_MIN_VEL: f32 = 0.35;
const INERTIA_STEP: std::time::Duration = std::time::Duration::from_millis(16);

#[derive(Default)]
pub(super) struct StripState {
    pub offset: f32,
    pub max_scroll: f32,
    pub velocity: f32,
    pub drag_start_x: Option<f32>,
    pub drag_start_offset: f32,
    pub last_x: f32,
    pub dragging: bool,
    pub suppressed_click: bool,
    pub indicator_drag: Option<(f32, f32)>,
    pub inertia_active: bool,
}

impl StripState {
    pub fn clamp(&mut self) {
        self.offset = self.offset.clamp(0., self.max_scroll.max(0.));
    }

    pub fn begin_drag(&mut self, x: f32) {
        self.drag_start_x = Some(x);
        self.drag_start_offset = self.offset;
        self.last_x = x;
        self.velocity = 0.;
        self.dragging = false;
        self.suppressed_click = false;
        self.inertia_active = false;
    }

    pub fn move_drag(&mut self, x: f32) -> bool {
        if let Some((track_left, track_w)) = self.indicator_drag {
            if track_w > 0. && self.max_scroll > 0. {
                let ratio = ((x - track_left) / track_w).clamp(0., 1.);
                self.offset = ratio * self.max_scroll;
            }
            return true;
        }
        let Some(start) = self.drag_start_x else {
            return false;
        };
        if !self.dragging && (x - start).abs() >= DRAG_THRESHOLD {
            self.dragging = true;
            self.suppressed_click = true;
        }
        if self.dragging {
            let delta = x - self.last_x;
            self.last_x = x;
            self.velocity = self.velocity * 0.4 + (-delta) * 0.6;
            self.offset = (self.drag_start_offset - (x - start)).clamp(0., self.max_scroll.max(0.));
            return true;
        }
        false
    }

    pub fn end_drag(&mut self) -> bool {
        if self.indicator_drag.take().is_some() {
            return false;
        }
        let was_dragging = self.dragging;
        self.drag_start_x = None;
        self.dragging = false;
        if was_dragging && self.velocity.abs() > INERTIA_MIN_VEL && self.max_scroll > 0. {
            self.inertia_active = true;
            return true;
        }
        self.velocity = 0.;
        false
    }

    pub fn step_inertia(&mut self) -> bool {
        if !self.inertia_active {
            return false;
        }
        self.offset += self.velocity;
        if self.offset <= 0. || self.offset >= self.max_scroll {
            self.clamp();
            self.velocity = 0.;
            self.inertia_active = false;
            return false;
        }
        self.velocity *= INERTIA_DECAY;
        if self.velocity.abs() < INERTIA_MIN_VEL {
            self.velocity = 0.;
            self.inertia_active = false;
            return false;
        }
        true
    }
}

#[derive(Default)]
pub(super) struct HomeState {
    pub favorites: StripState,
    pub opened: StripState,
}

impl HomeState {
    pub fn strip_mut(&mut self, group: NavGroup) -> &mut StripState {
        match group {
            NavGroup::Favorites => &mut self.favorites,
            NavGroup::Opened => &mut self.opened,
        }
    }

    pub fn strip(&self, group: NavGroup) -> &StripState {
        match group {
            NavGroup::Favorites => &self.favorites,
            NavGroup::Opened => &self.opened,
        }
    }

    pub fn handle_mouse_move(&mut self, x: f32) -> bool {
        let a = self.favorites.move_drag(x);
        let b = self.opened.move_drag(x);
        a || b
    }

    pub fn handle_mouse_up(&mut self) -> Option<NavGroup> {
        if self.favorites.end_drag() {
            return Some(NavGroup::Favorites);
        }
        if self.opened.end_drag() {
            return Some(NavGroup::Opened);
        }
        None
    }
}

impl Viewer {
    pub(super) fn spawn_home_inertia(&self, group: NavGroup, cx: &mut Context<Self>) {
        cx.spawn(async move |view, cx| {
            loop {
                cx.background_executor().timer(INERTIA_STEP).await;
                let keep_going = view
                    .update(cx, |v, cx| {
                        let more = v.home.update(cx, |h, _| h.strip_mut(group).step_inertia());
                        cx.notify();
                        more
                    })
                    .unwrap_or(false);
                if !keep_going {
                    break;
                }
            }
        })
        .detach();
    }

    fn home_section(
        &mut self,
        group: NavGroup,
        title: &'static str,
        paths: Vec<PathBuf>,
        content_w: f32,
        scale: f32,
        cx: &mut Context<Self>,
    ) -> Div {
        let total_cards = paths.len() + 1;
        let track_w = total_cards as f32 * CARD_W + total_cards.saturating_sub(1) as f32 * CARD_GAP;
        let max_scroll = (track_w - content_w).max(0.);
        let offset = self.home.update(cx, |h, _| {
            let s = h.strip_mut(group);
            s.max_scroll = max_scroll;
            s.clamp();
            s.offset
        });

        let request_w = layout::thumbnail_request(CARD_W, scale);
        let request_h = layout::thumbnail_request(CARD_H, scale);
        let mut cards = Vec::with_capacity(total_cards);
        let mut cover_wanted = Vec::new();
        let group_id = match group {
            NavGroup::Favorites => "fav",
            NavGroup::Opened => "open",
        };

        for (i, path) in paths.into_iter().enumerate() {
            let label = path
                .file_name()
                .unwrap_or(path.as_os_str())
                .to_string_lossy()
                .into_owned();
            let cover = self
                .service
                .view_model()
                .cover_image(&path)
                .map(|img_path| {
                    self.image_cache
                        .read(cx)
                        .resolve(&self.service.request(img_path, request_w, request_h))
                });
            if cover.is_none() {
                self.service.request_cover(path.clone());
            }
            let image = cover
                .as_ref()
                .and_then(|req| self.image_cache.read(cx).get(req));
            if let Some(req) = cover.filter(|r| !self.image_cache.read(cx).failed(r)) {
                cover_wanted.push(req);
            }

            let open_path = path.clone();
            let bg_path = path.clone();
            let card = div()
                .id((
                    "home-card",
                    i + if group == NavGroup::Opened { 10_000 } else { 0 },
                ))
                .relative()
                .flex_none()
                .w(px(CARD_W))
                .h(px(CARD_H))
                .rounded(px(6.))
                .overflow_hidden()
                .bg(rgb(0x1a1a1a))
                .border_1()
                .border_color(rgb(0x2a2a2a))
                .hover(|d| d.border_color(rgb(sidebar::SAND)))
                .cursor_pointer()
                .on_mouse_down(
                    MouseButton::Middle,
                    cx.listener(move |v, _, _, cx| {
                        cx.stop_propagation();
                        let cmd = match group {
                            NavGroup::Favorites => {
                                ViewerCommand::BackgroundFavorite(bg_path.clone())
                            }
                            NavGroup::Opened => ViewerCommand::BackgroundOpened(bg_path.clone()),
                        };
                        v.command(cmd, cx);
                    }),
                )
                .on_click(cx.listener(move |v, e: &ClickEvent, _, cx| {
                    cx.stop_propagation();
                    let suppressed = v.home.read(cx).strip(group).suppressed_click;
                    if !suppressed && e.click_count() == 1 {
                        let cmd = match group {
                            NavGroup::Favorites => ViewerCommand::OpenFavorite(open_path.clone()),
                            NavGroup::Opened => ViewerCommand::OpenOpened(open_path.clone()),
                        };
                        v.command(cmd, cx);
                    }
                }))
                .child(if let Some(data) = image {
                    img(data)
                        .absolute()
                        .left_0()
                        .top_0()
                        .w(px(CARD_W))
                        .h(px(CARD_H))
                        .object_fit(ObjectFit::Cover)
                        .into_any_element()
                } else {
                    div()
                        .size_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(sidebar::folder_icon(true, false))
                        .into_any_element()
                })
                .child(
                    div()
                        .absolute()
                        .left_0()
                        .right_0()
                        .bottom_0()
                        .h(px(44.))
                        .bg(gpui::linear_gradient(
                            180.,
                            gpui::linear_color_stop(rgba(0x00000000), 0.),
                            gpui::linear_color_stop(rgba(0x000000d8), 1.),
                        )),
                )
                .child(
                    div()
                        .absolute()
                        .left(px(10.))
                        .right(px(10.))
                        .bottom(px(8.))
                        .text_sm()
                        .text_color(rgb(0xf2efe9))
                        .truncate()
                        .child(label),
                );
            cards.push(card.into_any_element());
        }

        if !cover_wanted.is_empty() {
            let missing: Vec<_> = cover_wanted
                .iter()
                .filter(|r| self.image_cache.read(cx).get(r).is_none())
                .cloned()
                .collect();
            self.service.request_images(&cover_wanted, &[], missing);
        }

        let more_card = div()
            .id(("home-more", usize::from(group == NavGroup::Opened)))
            .flex_none()
            .w(px(CARD_W))
            .h(px(CARD_H))
            .rounded(px(6.))
            .bg(rgb(0x161616))
            .border_1()
            .border_color(rgb(0x2a2a2a))
            .hover(|d| d.border_color(rgb(sidebar::SAND)).bg(rgb(0x1f1d1b)))
            .cursor_pointer()
            .flex()
            .items_center()
            .justify_center()
            .text_sm()
            .text_color(rgb(0xd8d2cc))
            .child("もっと見る")
            .on_click(cx.listener(move |v, e: &ClickEvent, _, cx| {
                cx.stop_propagation();
                let suppressed = v.home.read(cx).strip(group).suppressed_click;
                if !suppressed && e.click_count() == 1 {
                    let cmd = match group {
                        NavGroup::Favorites => ViewerCommand::OpenFavoritesIndex,
                        NavGroup::Opened => ViewerCommand::OpenOpenedIndex,
                    };
                    v.command(cmd, cx);
                }
            }));
        cards.push(more_card.into_any_element());

        let indicator = (max_scroll > 0.5).then(|| {
            let thumb_ratio = (content_w / track_w).clamp(0.18, 1.);
            let thumb_w = (INDICATOR_W * thumb_ratio).max(20.);
            let thumb_travel = (INDICATOR_W - thumb_w).max(0.);
            let thumb_x = if max_scroll > 0. {
                (offset / max_scroll).clamp(0., 1.) * thumb_travel
            } else {
                0.
            };
            div().w_full().mt(px(14.)).flex().justify_center().child(
                div()
                    .id(("home-indicator", usize::from(group == NavGroup::Opened)))
                    .relative()
                    .w(px(INDICATOR_W))
                    .h(px(12.))
                    .flex()
                    .items_center()
                    .cursor_pointer()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |v, e: &MouseDownEvent, window, cx| {
                            cx.stop_propagation();
                            let view_w = f32::from(window.viewport_size().width);
                            let track_left = (view_w - INDICATOR_W) / 2.;
                            let ratio = ((f32::from(e.position.x) - track_left) / INDICATOR_W)
                                .clamp(0., 1.);
                            v.home.update(cx, |h, _| {
                                let s = h.strip_mut(group);
                                s.inertia_active = false;
                                s.offset = ratio * s.max_scroll;
                                s.indicator_drag = Some((track_left, INDICATOR_W));
                            });
                            cx.notify();
                        }),
                    )
                    .child(
                        div()
                            .relative()
                            .w(px(INDICATOR_W))
                            .h(px(INDICATOR_H))
                            .rounded(px(2.))
                            .bg(rgb(0x2c2a28))
                            .child(
                                div()
                                    .absolute()
                                    .top_0()
                                    .left(px(thumb_x))
                                    .w(px(thumb_w))
                                    .h(px(INDICATOR_H))
                                    .rounded(px(2.))
                                    .bg(rgb(sidebar::SAND)),
                            ),
                    ),
            )
        });

        div()
            .w_full()
            .flex()
            .flex_col()
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(0xe8e2dc))
                    .mb(px(12.))
                    .child(title),
            )
            .child(
                div()
                    .id(("home-strip", usize::from(group_id == "open")))
                    .relative()
                    .w_full()
                    .h(px(CARD_H))
                    .overflow_hidden()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |v, e: &MouseDownEvent, _, cx| {
                            v.home.update(cx, |h, _| {
                                h.strip_mut(group).begin_drag(f32::from(e.position.x));
                            });
                        }),
                    )
                    .child(
                        div()
                            .absolute()
                            .top_0()
                            .left(px(-offset))
                            .flex()
                            .gap(px(CARD_GAP))
                            .children(cards),
                    ),
            )
            .children(indicator)
    }

    pub(super) fn render_home(
        &mut self,
        width: f32,
        height: f32,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let favorites: Vec<_> = self.service.view_model().favorites().cloned().collect();
        let opened: Vec<_> = self.service.view_model().opened().cloned().collect();
        let scale = window.scale_factor();

        let content_w = (width - SIDE_PAD * 2.).clamp(CARD_W, MAX_CONTENT_W);
        let top_pad = ((height - 380.) * 0.38).clamp(32., 120.);

        if favorites.is_empty() && opened.is_empty() {
            return div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .text_sm()
                .text_color(rgb(theme::TEXT_MUTED))
                .child("「フォルダを開く…」または Ctrl+O でフォルダを追加");
        }

        let mut column = div().w(px(content_w)).flex().flex_col().gap(px(36.));

        let has_favorites = !favorites.is_empty();
        let has_opened = !opened.is_empty();
        if has_favorites {
            column = column.child(self.home_section(
                NavGroup::Favorites,
                "お気に入り",
                favorites,
                content_w,
                scale,
                cx,
            ));
        }
        if has_favorites && has_opened {
            column = column.child(div().w_full().h(px(1.)).bg(rgb(0x2a2724)));
        }
        if has_opened {
            column = column.child(self.home_section(
                NavGroup::Opened,
                "フォルダ",
                opened,
                content_w,
                scale,
                cx,
            ));
        }

        div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .pt(px(top_pad))
            .px(px(SIDE_PAD))
            .overflow_hidden()
            .child(column)
    }
}
