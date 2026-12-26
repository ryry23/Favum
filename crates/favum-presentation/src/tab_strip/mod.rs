mod metrics;
mod preview;
use preview::{TabContentProps, render_tab_content, tab_close_cover, tab_fade};

use super::*;
use crate::title_bar::HEIGHT;
use favum_application::viewing::TabKind;
use metrics::{
    PREVIEW_HEIGHT, PREVIEW_WIDTH, TAB_GAP, TAB_ICON, TAB_PAD, TAB_TIP_DELAY, should_show_tab_tip,
    tab_close_right, tab_close_slot, tab_close_width, tip_bounds,
};
pub(crate) use metrics::{
    TAB_HIGHLIGHT, TAB_NEW, TabDrag, TabPreview, added_tab_index, highlight_after_close,
    highlight_after_move, tab_highlight_active, tab_margin, tab_tip_ready, tab_width,
    visual_tab_order,
};

fn tab_icon(kind: TabKind, active: bool, icon_size: f32) -> Div {
    let glyph = match kind {
        TabKind::Home => "\u{e80f}",
        TabKind::Folder => theme::ICON_FOLDER,
        TabKind::Image => "\u{eb9f}",
        TabKind::Document => "\u{e736}",
        TabKind::Media => "\u{e768}",
    };
    div()
        .flex_none()
        .font_family(theme::FONT_ICON)
        .text_size(px(icon_size))
        .text_color(rgb(if active {
            if kind == TabKind::Folder {
                theme::sand()
            } else {
                theme::text_primary()
            }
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
        let split = self.sidebar_split(width, cx);
        let count = self.service.view_model().tab_count();
        let home_pinned = count > 0 && self.service.view_model().tab_kind(0) == TabKind::Home;
        let x = f32::from(p.x);
        let y = f32::from(p.y);
        let outcome = self.title_bar.update(cx, |t, _| {
            t.update_tab_drag(title_bar::TabDragUpdate {
                x,
                y,
                width,
                split,
                count,
                home_pinned,
                release,
            })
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
        let blocked = fullscreen || menu_open || is_picking;
        let index = self.title_bar.update(cx, |t, _| t.ready_hover_tab(blocked));
        let edge = layout::view_bound(PREVIEW_WIDTH, window.scale_factor()).min(512);
        let id = self.service.update_tab_preview(index, edge);
        self.title_bar
            .update(cx, |t, _| t.sync_preview_id(id, window));
        if let Some(image) = self.service.take_tab_preview()
            && image.size.iter().all(|&n| n > 0 && n <= edge as usize)
            && let Some(render_image) =
                crate::ui::render_image(image.size[0], image.size[1], image.rgba)
        {
            self.title_bar
                .update(cx, |t, _| t.replace_preview_image(render_image, window));
        }
    }
}

impl Viewer {
    fn handle_tab_hover(&mut self, index: usize, over: bool, cx: &mut Context<Self>) {
        let changed = if over
            && self.title_bar.read(cx).drag.is_none()
            && self.menu.is_none()
            && !self.service.view_model().is_picking()
        {
            let started = self.title_bar.update(cx, |t, _| t.begin_tab_hover(index));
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
            started
        } else {
            self.title_bar.update(cx, |t, _| t.end_tab_hover(index))
        };
        if changed {
            cx.notify();
        }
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
                                t.begin_tab_drag(index, f32::from(event.position.x));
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
        let kind = self.service.view_model().tab_kind(index);
        let label = text::tab_label(kind, self.service.view_model().tab_name(index));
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
                        v.title_bar.update(cx, |t, _| t.clear_tab_hover());
                        v.submenu_open = false;
                        v.menu = Some(menus::Popup::tab(event.position, index, path, file));
                        cx.stop_propagation();
                        cx.notify();
                    }
                }),
            );
        if dragging {
            tab = tab
                .opacity(theme::OPACITY_DRAGGING)
                .border_t_2()
                .border_color(rgb(theme::sand()));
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
        .text_size(px(theme::TEXT_SIZE_XS))
        .child(theme::ICON_CLOSE)
        .on_click(move |_, window, cx| {
            on_close(window, cx);
        })
}
