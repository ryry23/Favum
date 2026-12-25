mod metrics;

use super::*;
use crate::title_bar::{HEIGHT, split_width};
use favum_application::viewing::TabKind;
use metrics::{
    PREVIEW_HEIGHT, PREVIEW_WIDTH, TAB_GAP, TAB_ICON, TAB_PAD, TAB_TIP_DELAY, should_show_tab_tip,
    tab_close_right, tab_close_slot, tab_close_width, tip_bounds,
};
pub(crate) use metrics::{
    TAB_HIGHLIGHT, TAB_NEW, TabDrag, TabPreview, added_tab_index, highlight_after_close,
    highlight_after_move, tab_highlight_active, tab_margin, tab_tip_ready, tab_width,
};

fn tab_icon(kind: TabKind, active: bool, icon_size: f32) -> Div {
    let glyph = match kind {
        TabKind::Home => "\u{e80f}",
        TabKind::Folder => {
            return icons::folder_icon(false, active).w(px(icon_size));
        }
        TabKind::Image => "\u{eb9f}",
        TabKind::Document => "\u{e736}",
        TabKind::Media => "\u{e768}",
    };
    div()
        .flex_none()
        .font_family(theme::FONT_ICON)
        .text_size(px(icon_size))
        .text_color(rgb(if active {
            theme::text_primary()
        } else {
            theme::text_muted()
        }))
        .child(glyph)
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
        let home_pinned = count > 0 && self.service.view_model().tab_kind(0) == TabKind::Home;
        let x = f32::from(p.x);
        let y = f32::from(p.y);
        let outcome = self.title_bar.update(cx, |t, _| {
            let drag = t.drag.as_mut()?;
            drag.update(x, y, width, split, count);
            drag.clamp_home_pinned(home_pinned);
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
        let edge = layout::view_bound(PREVIEW_WIDTH, window.scale_factor()).min(512);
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
                if let Some(old) = t.preview.image.take() {
                    let _ = window.drop_image(old);
                }
                t.preview.image = Some(Arc::new(RenderImage::new(vec![image::Frame::new(buffer)])));
            });
        }
    }
}

struct TabTipCardProps {
    name: String,
    progress: Option<String>,
    left: f32,
    card_width: f32,
    preview: Option<(f32, f32, Option<Arc<RenderImage>>)>,
}

fn render_tab_tip_card(props: TabTipCardProps) -> Div {
    let TabTipCardProps {
        name,
        progress,
        left,
        card_width,
        preview,
    } = props;
    let preview = preview.map(|(w, h, image)| {
        div()
            .relative()
            .flex_none()
            .w(px(w))
            .h(px(h))
            .overflow_hidden()
            .rounded(px(10.))
            .bg(rgb(theme::bg_sidebar()))
            .children(image.map(|data| {
                img(data)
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
                .text_color(rgb(theme::text_white()))
                .child(name),
        )
        .children(progress.map(|text| {
            div()
                .flex_none()
                .text_color(rgb(theme::text_dim()))
                .child(text)
        }));
    ui::popup()
        .absolute()
        .top(px(HEIGHT + 4.))
        .left(px(left))
        .max_w(px(card_width))
        .p(px(6.))
        .flex()
        .flex_col()
        .gap(px(6.))
        .children(preview)
        .child(footer)
}

impl Viewer {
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
        if matches!(self.service.view_model().tab_kind(index), TabKind::Home) {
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
            (w, h, preview_image.cloned())
        });
        let card_width = if preview.is_some() {
            PREVIEW_WIDTH.min((limit - 16.).max(1.)) + 12.
        } else {
            limit
        };
        Some(render_tab_tip_card(TabTipCardProps {
            name,
            progress,
            left,
            card_width,
            preview,
        }))
    }
}

struct TabContentProps {
    kind: TabKind,
    label: String,
    active: bool,
    compact: bool,
    icon_size: f32,
}

fn render_tab_content(props: TabContentProps) -> Div {
    div()
        .flex()
        .w_full()
        .items_center()
        .gap(px(if props.compact { 2. } else { TAB_GAP }))
        .child(tab_icon(props.kind, props.active, props.icon_size))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_sm()
                .whitespace_nowrap()
                .overflow_hidden()
                .child(props.label),
        )
}

fn tab_fade(fade_bg: u32, show_close: bool, compact: bool) -> Div {
    let fade_right = if show_close {
        tab_close_slot(compact)
    } else {
        0.
    };
    let fade_width = if compact { 12. } else { 22. };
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
        ))
}

fn tab_close_cover(fade_bg: u32, compact: bool) -> Div {
    div()
        .absolute()
        .top_0()
        .bottom_0()
        .right_0()
        .w(px(tab_close_slot(compact)))
        .bg(rgb(fade_bg))
}

impl Viewer {
    fn handle_tab_hover(&mut self, index: usize, over: bool, cx: &mut Context<Self>) {
        if over
            && self.title_bar.read(cx).drag.is_none()
            && self.menu.is_none()
            && !self.service.view_model().is_picking()
        {
            let started = self.title_bar.update(cx, |t, _| {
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
                        if tab_tip_ready(tb.tip_at, Instant::now()) && tb.hover_tab == Some(index) {
                            cx.notify();
                        }
                    })
                    .ok();
                })
                .detach();
            }
        } else {
            self.title_bar.update(cx, |t, _| {
                if t.hover_tab == Some(index) {
                    t.hover_tab = None;
                    t.tip_at = None;
                }
            });
        }
        cx.notify();
    }

    fn tab_select_area(
        &self,
        index: usize,
        compact: bool,
        show_close: bool,
        content: Div,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        div()
            .id(("tab-select", index))
            .h_full()
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .overflow_hidden()
            .pl(px(if compact { 2. } else { TAB_PAD }))
            .pr(px(if show_close {
                tab_close_slot(compact)
            } else {
                0.
            }))
            .cursor_pointer()
            .child(content)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |v, event: &MouseDownEvent, _, cx| {
                    if !v.service.view_model().is_picking() {
                        if v.service.view_model().tab_kind(index) == TabKind::Home {
                            v.command(ViewerCommand::SelectTab(index), cx);
                        } else {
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
                    }
                }),
            )
    }

    pub(super) fn tab_button(
        &self,
        index: usize,
        width: f32,
        margin: f32,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let active = index == self.service.view_model().active_index();
        let highlighted = self.title_bar.read(cx).highlight_tab == Some(index)
            && tab_highlight_active(self.title_bar.read(cx).highlight_at, Instant::now());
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
            .h(px(30.))
            .mt(px(6.))
            .mr(px(margin))
            .flex_none()
            .w(px(width))
            .overflow_hidden()
            .flex()
            .items_center()
            .rounded_t(px(theme::RADIUS_TAB))
            .text_color(rgb(if active {
                theme::text_primary()
            } else if hovered {
                theme::text_secondary()
            } else {
                theme::text_muted()
            }))
            .on_hover(cx.listener(move |v, over: &bool, _, cx| {
                v.handle_tab_hover(index, *over, cx);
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
                            TabKind::Home | TabKind::Folder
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
            tab.bg(rgb(theme::bg_list()))
                .border_t_1()
                .border_l_1()
                .border_r_1()
                .border_color(rgb(theme::bg_active()))
        } else {
            tab.hover(|s| s.bg(rgb(theme::bg_hover())))
        };
        if highlighted {
            tab = tab.border_t_2().border_color(rgb(theme::sand()));
        }
        let count = self.service.view_model().tab_count();
        let locked_home = count == 1 && kind == TabKind::Home;
        let show_close = width >= 44. && (active || hovered) && !locked_home;
        let content = render_tab_content(TabContentProps {
            kind,
            label,
            active,
            compact,
            icon_size,
        });
        tab = tab.child(self.tab_select_area(index, compact, show_close, content, cx));
        let fade_bg = if active {
            theme::bg_list()
        } else if hovered {
            theme::bg_hover()
        } else {
            theme::bg_base()
        };
        tab = tab.child(tab_fade(fade_bg, show_close, compact));
        if show_close {
            tab = tab.child(tab_close_cover(fade_bg, compact));
            let close_view = cx.entity().downgrade();
            tab = tab.child(tab_close_button(index, active, compact, move |_, cx| {
                let _ = close_view.update(cx, |v, cx| {
                    cx.stop_propagation();
                    v.command(ViewerCommand::CloseTab(index), cx);
                });
            }));
        }
        tab
    }
}

fn tab_close_button(
    index: usize,
    active: bool,
    compact: bool,
    on_close: impl Fn(&mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    div()
        .id(("tab-close", index))
        .absolute()
        .right(px(tab_close_right(compact)))
        .top(px(4.))
        .w(px(tab_close_width(compact)))
        .h(px(22.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(theme::RADIUS_TAB))
        .bg(rgb(if active {
            theme::bg_list()
        } else {
            theme::bg_hover()
        }))
        .text_color(rgb(theme::text_muted()))
        .cursor_pointer()
        .hover(|s| {
            s.bg(rgb(theme::bg_tab_close_hover()))
                .text_color(rgb(theme::text_primary()))
        })
        .font_family(theme::FONT_ICON)
        .text_size(px(9.))
        .child("\u{e8bb}")
        .on_click(move |_, window, cx| {
            on_close(window, cx);
        })
}
