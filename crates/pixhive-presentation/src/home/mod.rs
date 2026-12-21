// ホーム画面の各セクション描画（見出し・カード・横スクロール連携）を1ファイルにまとめている。
// 慣性スクロールと状態計算は strip.rs へ分離済み。
mod strip;

use super::*;
use pixhive_application::viewing::NavGroup;
use std::path::PathBuf;
use strip::{INERTIA_STEP, StripState};

const CARD_W: f32 = 200.;
const CARD_H: f32 = 125.;
const CARD_GAP: f32 = 12.;
const INDICATOR_W: f32 = 96.;
const INDICATOR_H: f32 = 3.;
const MAX_CONTENT_W: f32 = 1200.;
const SIDE_PAD: f32 = 32.;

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

fn section_heading(title: &'static str) -> Div {
    div()
        .text_sm()
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(theme::TEXT_HOME_HEADING))
        .mb(px(12.))
        .child(title)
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

    fn home_card(
        &mut self,
        group: NavGroup,
        index: usize,
        path: PathBuf,
        request_size: [u32; 2],
        cover_wanted: &mut Vec<pixhive_application::loading::ImageRequest>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let [request_w, request_h] = request_size;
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
        let bg_path = path;
        let id = index + if group == NavGroup::Opened { 10_000 } else { 0 };
        div()
            .id(("home-card", id))
            .relative()
            .flex_none()
            .w(px(CARD_W))
            .h(px(CARD_H))
            .rounded(px(6.))
            .overflow_hidden()
            .bg(rgb(theme::BG_HOME_CARD))
            .border_1()
            .border_color(rgb(theme::BORDER_HOME_CARD))
            .hover(|d| d.border_color(rgb(sidebar::SAND)))
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Middle,
                cx.listener(move |v, _, _, cx| {
                    cx.stop_propagation();
                    let cmd = match group {
                        NavGroup::Favorites => ViewerCommand::BackgroundFavorite(bg_path.clone()),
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
                        gpui::linear_color_stop(rgba(theme::BG_SCRIM_CLEAR), 0.),
                        gpui::linear_color_stop(rgba(theme::BG_SCRIM_DARK), 1.),
                    )),
            )
            .child(
                div()
                    .absolute()
                    .left(px(10.))
                    .right(px(10.))
                    .bottom(px(8.))
                    .text_sm()
                    .text_color(rgb(theme::TEXT_HOME_TITLE))
                    .truncate()
                    .child(label),
            )
            .into_any_element()
    }

    fn home_more_card(&self, group: NavGroup, cx: &mut Context<Self>) -> AnyElement {
        div()
            .id(("home-more", usize::from(group == NavGroup::Opened)))
            .flex_none()
            .w(px(CARD_W))
            .h(px(CARD_H))
            .rounded(px(6.))
            .bg(rgb(theme::BG_HOME_ACTION))
            .border_1()
            .border_color(rgb(theme::BORDER_HOME_CARD))
            .hover(|d| {
                d.border_color(rgb(sidebar::SAND))
                    .bg(rgb(theme::BG_HOME_ACTION_HOVER))
            })
            .cursor_pointer()
            .flex()
            .items_center()
            .justify_center()
            .text_sm()
            .text_color(rgb(theme::TEXT_WARM))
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
            }))
            .into_any_element()
    }

    fn home_indicator(
        &self,
        group: NavGroup,
        content_w: f32,
        track_w: f32,
        max_scroll: f32,
        offset: f32,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        (max_scroll > 0.5).then(|| {
            let thumb_ratio = (content_w / track_w).clamp(0.18, 1.);
            let thumb_w = (INDICATOR_W * thumb_ratio).max(20.);
            let thumb_travel = (INDICATOR_W - thumb_w).max(0.);
            let thumb_x = (offset / max_scroll).clamp(0., 1.) * thumb_travel;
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
                            .bg(rgb(theme::BG_HOME_PLACEHOLDER))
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
        })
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
        for (i, path) in paths.into_iter().enumerate() {
            cards.push(self.home_card(
                group,
                i,
                path,
                [request_w, request_h],
                &mut cover_wanted,
                cx,
            ));
        }
        if !cover_wanted.is_empty() {
            let missing: Vec<_> = cover_wanted
                .iter()
                .filter(|r| self.image_cache.read(cx).get(r).is_none())
                .cloned()
                .collect();
            self.service.request_images(&cover_wanted, &[], missing);
        }
        cards.push(self.home_more_card(group, cx));
        let indicator = self.home_indicator(group, content_w, track_w, max_scroll, offset, cx);

        div()
            .w_full()
            .flex()
            .flex_col()
            .child(section_heading(title))
            .child(
                div()
                    .id(("home-strip", usize::from(group == NavGroup::Opened)))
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
        let (has_favorites, has_opened) = (!favorites.is_empty(), !opened.is_empty());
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
            column = column.child(div().w_full().h(px(1.)).bg(rgb(theme::BG_HOME_DIVIDER)));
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
