use super::*;
use crate::title_bar::{CONTROLS, DRAG, HEIGHT, PLUS_WIDTH, split_width};
use pixhive_application::viewing::TabKind;
use std::time::Duration;

const TAB_PAD: f32 = 9.;
const TAB_ICON: f32 = 14.;
const TAB_GAP: f32 = 6.;
const TAB_MARGIN: f32 = 4.;
const PREVIEW_WIDTH: f32 = 200.;
const PREVIEW_HEIGHT: f32 = 150.;
const TAB_TIP_DELAY: Duration = Duration::from_millis(400);

#[derive(Default)]
pub(super) struct TabPreview {
    pub(super) id: Option<u64>,
    pub(super) image: Option<Arc<RenderImage>>,
}

impl TabPreview {
    pub fn clear(&mut self, window: &mut Window) {
        if let Some(image) = self.image.take() {
            let _ = window.drop_image(image);
        }
        self.id = None;
    }
}

fn tab_icon(kind: TabKind, active: bool, icon_size: f32) -> Div {
    let glyph = match kind {
        TabKind::Home => "\u{e80f}",
        TabKind::FavoritesList => "\u{e735}",
        TabKind::OpenedList | TabKind::Folder => {
            return sidebar::folder_icon(false, active).w(px(icon_size));
        }
        TabKind::Image => "\u{eb9f}",
        TabKind::Document => "\u{e736}",
        TabKind::Media => "\u{e768}",
    };
    div()
        .flex_none()
        .font_family("Segoe MDL2 Assets")
        .text_size(px(icon_size))
        .text_color(rgb(if active {
            theme::TEXT_PRIMARY
        } else {
            theme::TEXT_MUTED
        }))
        .child(glyph)
}

pub(super) fn tip_bounds(width: f32, origin: f32) -> (f32, f32) {
    let limit = (width - 12.).clamp(1., 640.);
    (origin.min(width - limit - 6.).max(0.), limit)
}

pub(super) fn tab_tip_ready(since: Option<Instant>, now: Instant) -> bool {
    since.is_some_and(|start| now.saturating_duration_since(start) >= TAB_TIP_DELAY)
}

pub(super) fn tab_margin(width: f32, split: f32, count: usize) -> f32 {
    let n = count.max(1) as f32;
    let available = (width - split - CONTROLS - DRAG - PLUS_WIDTH).max(0.);
    if available / n >= TAB_MARGIN + 4. {
        TAB_MARGIN
    } else {
        0.
    }
}

pub(super) fn tab_width(width: f32, split: f32, count: usize) -> f32 {
    let n = count.max(1) as f32;
    let margin = tab_margin(width, split, count);
    ((width - split - CONTROLS - DRAG - PLUS_WIDTH - margin * n).max(0.) / n).min(180.)
}

#[cfg(test)]
pub(super) fn tab_step(width: f32, split: f32, count: usize) -> f32 {
    tab_width(width, split, count) + tab_margin(width, split, count)
}

pub(super) fn tab_label_truncated(width: f32, label: &str) -> bool {
    let compact = width < 60.;
    let pad = if compact { 2. } else { TAB_PAD };
    let gap = if compact { 2. } else { TAB_GAP };
    let icon = if compact {
        12f32.min((width - 4.).max(1.))
    } else {
        TAB_ICON
    };
    let available = (width - pad - icon - gap - 6.).max(0.);
    let estimated: f32 = label
        .chars()
        .map(|c| if c.is_ascii() { 7. } else { 13. })
        .sum();
    estimated > available
}

pub(super) fn should_show_tab_tip(
    has_preview: bool,
    has_progress: bool,
    width: f32,
    label: &str,
) -> bool {
    has_preview || has_progress || tab_label_truncated(width, label)
}

pub(super) struct TabDrag {
    pub(super) from: usize,
    pub(super) start: f32,
    pub(super) moving: bool,
    pub(super) slot: Option<usize>,
}

impl TabDrag {
    pub(super) fn update(&mut self, x: f32, y: f32, width: f32, split: f32, count: usize) {
        self.moving |= (x - self.start).abs() >= 5.;
        let step = tab_width(width, split, count) + tab_margin(width, split, count);
        self.slot = if self.moving
            && step > 0.
            && (0.0..HEIGHT).contains(&y)
            && x >= split
            && x < width - CONTROLS
        {
            Some((((x - split) / step).round() as usize).min(count))
        } else {
            None
        };
    }
    pub(super) fn destination(&self) -> Option<usize> {
        let slot = self.slot?;
        Some(slot - usize::from(slot > self.from))
    }
}

impl Viewer {
    pub(super) fn track_tab(
        &mut self,
        p: Point<Pixels>,
        window: &Window,
        release: bool,
        cx: &mut Context<Self>,
    ) {
        let width = f32::from(window.viewport_size().width);
        let split = split_width(width, self.sidebar.read(cx).width());
        let count = self.service.view_model().tab_count();
        let x = f32::from(p.x);
        let y = f32::from(p.y);
        let outcome = self.title_bar.update(cx, |t, _| {
            let drag = t.drag.as_mut()?;
            drag.update(x, y, width, split, count);
            if release {
                let drag = t.drag.take().unwrap();
                Some(if let Some(to) = drag.destination() {
                    Some(ViewerCommand::MoveTab(drag.from, to))
                } else if !drag.moving {
                    Some(ViewerCommand::SelectTab(drag.from))
                } else {
                    None
                })
            } else {
                Some(None)
            }
        });
        let Some(command) = outcome else {
            return;
        };
        if let Some(command) = command {
            self.command(command, cx);
        }
        cx.notify();
    }

    pub(super) fn sync_tab_preview(
        &mut self,
        window: &mut Window,
        fullscreen: bool,
        cx: &mut Context<Self>,
    ) {
        let menu_open = self.menu.is_some();
        let is_picking = self.service.view_model().is_picking();
        let index = self.title_bar.update(cx, |t, _| {
            if fullscreen || menu_open || t.drag.is_some() || is_picking {
                t.hover_tab = None;
                t.tip_at = None;
            }
            t.hover_tab
                .filter(|_| tab_tip_ready(t.tip_at, Instant::now()))
        });
        let edge = layout::thumbnail_request(PREVIEW_WIDTH, window.scale_factor()).min(512);
        let id = self.service.update_tab_preview(index, edge);
        self.title_bar.update(cx, |t, _| {
            if t.preview.id != id {
                t.preview.clear(window);
                t.preview.id = id;
            }
        });
        if let Some(image) = self.service.take_tab_preview()
            && image.size.iter().all(|&n| n > 0 && n <= edge as usize)
            && let Some(buffer) =
                image::RgbaImage::from_raw(image.size[0] as u32, image.size[1] as u32, image.rgba)
        {
            self.title_bar.update(cx, |t, _| {
                t.preview.image = Some(Arc::new(RenderImage::new(vec![image::Frame::new(buffer)])));
            });
        }
    }

    pub(super) fn tab_tip_card(
        &self,
        index: usize,
        width: f32,
        height: f32,
        left_origin: f32,
        tab_w: f32,
        preview_data: &TabPreview,
    ) -> Option<Div> {
        let preview_id = preview_data.id;
        let preview_image = preview_data.image.as_ref();
        if matches!(
            self.service.view_model().tab_kind(index),
            TabKind::Home | TabKind::FavoritesList | TabKind::OpenedList
        ) {
            return None;
        }
        let (left, limit) = tip_bounds(width, left_origin);
        let kind = self.service.view_model().tab_kind(index);
        let name = self.service.view_model().tab_label(index);
        let progress = self
            .service
            .view_model()
            .tab_progress(index)
            .map(|(cur, total)| {
                if kind == TabKind::Document {
                    format!("{cur}/{total}p")
                } else {
                    format!("{cur}/{total}")
                }
            });
        if !should_show_tab_tip(preview_id.is_some(), progress.is_some(), tab_w, &name) {
            return None;
        }
        let preview = preview_id.map(|_| {
            let w = PREVIEW_WIDTH.min((limit - 16.).max(1.));
            let h = PREVIEW_HEIGHT.min((height - HEIGHT - 72.).max(1.));
            div()
                .relative()
                .flex_none()
                .w(px(w))
                .h(px(h))
                .overflow_hidden()
                .rounded(px(4.))
                .bg(rgb(theme::BG_TAB_IDLE))
                .children(preview_image.map(|data| {
                    img(data.clone())
                        .absolute()
                        .left_0()
                        .top_0()
                        .w(px(w))
                        .h(px(h))
                        .object_fit(ObjectFit::Contain)
                }))
        });
        let footer = div()
            .w_full()
            .flex()
            .items_center()
            .justify_between()
            .gap_3()
            .text_xs()
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_color(rgb(theme::TEXT_WHITE))
                    .child(name),
            )
            .children(progress.map(|text| {
                div()
                    .flex_none()
                    .text_color(rgb(theme::TEXT_DIM))
                    .child(text)
            }));
        let card_width = if preview.is_some() {
            PREVIEW_WIDTH.min((limit - 16.).max(1.)) + 12.
        } else {
            limit
        };
        Some(
            div()
                .absolute()
                .top(px(HEIGHT + 4.))
                .left(px(left))
                .max_w(px(card_width))
                .p(px(6.))
                .bg(rgb(theme::BG_TAB_PREVIEW))
                .border_1()
                .border_color(rgb(theme::BORDER_TAB_PREVIEW))
                .rounded(px(6.))
                .flex()
                .flex_col()
                .gap(px(6.))
                .children(preview)
                .child(footer),
        )
    }

    #[expect(
        clippy::too_many_lines,
        reason = "タブボタン1個分の GPUI 組み立てとドラッグ・ホバー・クリック登録をまとめている"
    )]
    pub(super) fn tab_button(
        &self,
        index: usize,
        width: f32,
        margin: f32,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let active = index == self.service.view_model().active_index();
        let label = self.service.view_model().tab_label(index);
        let kind = self.service.view_model().tab_kind(index);
        let compact = width < 60.;
        let icon_size = if compact {
            12f32.min((width - 4.).max(1.))
        } else {
            TAB_ICON
        };
        let tb = self.title_bar.read(cx);
        let hovered = tb.hover_tab == Some(index);
        let dragging = tb
            .drag
            .as_ref()
            .is_some_and(|d| d.moving && d.from == index);
        let mut tab = div()
            .id(("tab", index))
            .relative()
            .h(px(28.))
            .my(px(4.))
            .mr(px(margin))
            .flex_none()
            .w(px(width))
            .overflow_hidden()
            .flex()
            .items_center()
            .rounded(px(theme::RADIUS_UI))
            .text_color(rgb(if active {
                theme::TEXT_PRIMARY
            } else if hovered {
                theme::TEXT_SECONDARY
            } else {
                theme::TEXT_MUTED
            }))
            .on_hover(cx.listener(move |v, over: &bool, _, cx| {
                if *over
                    && v.title_bar.read(cx).drag.is_none()
                    && v.menu.is_none()
                    && !v.service.view_model().is_picking()
                {
                    let started = v.title_bar.update(cx, |t, _| {
                        if t.hover_tab != Some(index) {
                            t.hover_tab = Some(index);
                            t.tip_at = Some(Instant::now());
                            true
                        } else {
                            false
                        }
                    });
                    if started {
                        cx.spawn(async move |view, cx| {
                            cx.background_executor().timer(TAB_TIP_DELAY).await;
                            view.update(cx, |v, cx| {
                                let tb = v.title_bar.read(cx);
                                if tab_tip_ready(tb.tip_at, Instant::now())
                                    && tb.hover_tab == Some(index)
                                {
                                    cx.notify();
                                }
                            })
                            .ok();
                        })
                        .detach();
                    }
                } else {
                    v.title_bar.update(cx, |t, _| {
                        if t.hover_tab == Some(index) {
                            t.hover_tab = None;
                            t.tip_at = None;
                        }
                    });
                }
                cx.notify();
            }))
            .on_mouse_down(
                MouseButton::Middle,
                cx.listener(move |v, _, _, cx| {
                    cx.stop_propagation();
                    v.command(ViewerCommand::CloseTab(index), cx);
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |v, event: &MouseDownEvent, _, cx| {
                    if !v.service.view_model().is_picking() {
                        let path = v.service.view_model().tab_tip_path(index).cloned();
                        let file = !matches!(
                            v.service.view_model().tab_kind(index),
                            TabKind::Home
                                | TabKind::Folder
                                | TabKind::FavoritesList
                                | TabKind::OpenedList
                        );
                        v.title_bar.update(cx, |t, _| {
                            t.hover_tab = None;
                            t.tip_at = None;
                        });
                        v.submenu_open = false;
                        v.menu = Some(menus::Popup::tab(event.position, index, path, file));
                        cx.stop_propagation();
                        cx.notify();
                    }
                }),
            );
        if dragging {
            tab = tab.opacity(0.45);
        }
        tab = if active {
            tab.bg(rgb(theme::BG_ACTIVE))
                .border_1()
                .border_color(rgb(sidebar::SAND))
        } else {
            tab.hover(|s| s.bg(rgb(theme::BG_HOVER)))
        };
        let count = self.service.view_model().tab_count();
        let locked_home = count == 1 && kind == TabKind::Home;
        let show_close = width >= 44. && (active || hovered) && !locked_home;
        let content = div()
            .flex()
            .w_full()
            .items_center()
            .gap(px(if compact { 2. } else { TAB_GAP }))
            .child(tab_icon(kind, active, icon_size))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_sm()
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .child(label),
            );
        tab = tab.child(
            div()
                .id(("tab-select", index))
                .h_full()
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .pl(px(if compact { 2. } else { TAB_PAD }))
                .cursor_pointer()
                .child(content)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |v, event: &MouseDownEvent, _, cx| {
                        if !v.service.view_model().is_picking() {
                            v.title_bar.update(cx, |t, _| {
                                t.drag = Some(TabDrag {
                                    from: index,
                                    start: f32::from(event.position.x),
                                    moving: false,
                                    slot: None,
                                });
                                t.hover_tab = None;
                                t.tip_at = None;
                            });
                            cx.notify();
                        }
                    }),
                ),
        );
        let fade_bg = if active {
            theme::BG_ACTIVE
        } else if hovered {
            theme::BG_HOVER
        } else {
            theme::BG_BASE
        };
        let fade_right = if show_close {
            if compact { 17. } else { 25. }
        } else {
            0.
        };
        let fade_width = if compact { 12. } else { 22. };
        tab = tab.child(
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .right(px(fade_right))
                .w(px(fade_width))
                .bg(linear_gradient(
                    90.,
                    linear_color_stop(rgba(fade_bg << 8), 0.),
                    linear_color_stop(rgb(fade_bg), 1.),
                )),
        );
        if show_close {
            tab = tab.child(tab_close_button(index, active, compact, cx));
        }
        tab
    }
}

fn tab_close_button(
    index: usize,
    active: bool,
    compact: bool,
    cx: &mut Context<Viewer>,
) -> Stateful<Div> {
    div()
        .id(("tab-close", index))
        .absolute()
        .right(px(if compact { 1. } else { 3. }))
        .top(px(3.))
        .w(px(if compact { 16. } else { 22. }))
        .h(px(22.))
        .flex()
        .items_center()
        .justify_center()
        .rounded_sm()
        .bg(rgb(if active {
            theme::BG_ACTIVE
        } else {
            theme::BG_HOVER
        }))
        .cursor_pointer()
        .hover(|s| s.bg(rgb(theme::BG_TAB_CLOSE_HOVER)))
        .font_family("Segoe MDL2 Assets")
        .text_size(px(9.))
        .child("\u{e8bb}")
        .on_click(cx.listener(move |v, _, _, cx| {
            cx.stop_propagation();
            v.command(ViewerCommand::CloseTab(index), cx)
        }))
}

#[cfg(test)]
mod tests {
    use super::{
        CONTROLS, DRAG, should_show_tab_tip, split_width, tab_margin, tab_step, tab_tip_ready,
        tab_width,
    };
    use std::time::{Duration, Instant};
    #[test]
    fn tab_tip_fits_narrow_windows_and_the_last_tab() {
        assert_eq!(super::tip_bounds(480., 400.), (6., 468.));
        assert_eq!(super::tip_bounds(1100., 900.), (454., 640.));
    }
    #[test]
    fn tab_path_waits_before_it_appears() {
        let start = Instant::now();
        assert!(!tab_tip_ready(None, start));
        assert!(!tab_tip_ready(Some(start), start));
        assert!(tab_tip_ready(
            Some(start),
            start + Duration::from_millis(400)
        ));
    }
    #[test]
    fn tab_tip_skips_plain_untruncated_labels() {
        assert!(!should_show_tab_tip(false, false, 180., "folder"));
        assert!(should_show_tab_tip(true, false, 180., "folder"));
        assert!(should_show_tab_tip(false, true, 180., "folder"));
        assert!(should_show_tab_tip(
            false,
            false,
            80.,
            "very_long_folder_name"
        ));
    }
    #[test]
    fn drag_snaps_to_boundaries_and_cancels_outside() {
        let mut d = super::TabDrag {
            from: 1,
            start: 420.,
            moving: false,
            slot: None,
        };
        d.update(424., 10., 1100., 220., 3);
        assert!(!d.moving);
        d.update(240., 10., 1100., 220., 3);
        assert_eq!(d.destination(), Some(0));
        d.update(730., 10., 1100., 220., 3);
        assert_eq!(d.destination(), Some(2));
        d.update(730., 48., 1100., 220., 3);
        assert_eq!(d.destination(), None);
        d.update(1050., 10., 1100., 220., 3);
        assert_eq!(d.destination(), None);
        let step = tab_step(1100., 220., 3);
        d.update(220. + step * 2., 10., 1100., 220., 3);
        assert_eq!(d.slot, Some(2));
    }
    #[test]
    fn tabs_shrink_and_keep_drag_space() {
        for w in [360., 640., 1080.] {
            for n in [1, 3, 15] {
                let split = split_width(w, 200.);
                let margin = tab_margin(w, split, n);
                let tw = tab_width(w, split, n);
                assert!(split >= 152. && tw > 0. && tw <= 180.);
                assert!(split + (tw + margin) * n as f32 + CONTROLS + DRAG <= w + 0.01);
            }
        }
        assert_eq!(split_width(900., 280.), 280.);
    }
}
