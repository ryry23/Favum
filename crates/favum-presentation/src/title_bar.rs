use super::*;
use crate::tab_strip::{
    TAB_NEW, TabDrag, TabPreview, tab_highlight_active, tab_margin, tab_tip_ready, tab_width,
};

pub(super) struct TabDragUpdate {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub split: f32,
    pub count: usize,
    pub home_pinned: bool,
    pub release: bool,
}

#[derive(Default)]
pub(super) struct TitleBar {
    pub(super) drag: Option<TabDrag>,
    pub(super) hover_tab: Option<usize>,
    pub(super) preview: TabPreview,
    pub(super) tip_at: Option<Instant>,
    pub(super) hover_nav: Option<usize>,
    pub(super) highlight_tab: Option<usize>,
    pub(super) highlight_at: Option<Instant>,
    pub(super) highlight_seq: u64,
    pub(super) plus_pressed: bool,
}

impl TitleBar {
    pub(super) fn clear_hover(&mut self) {
        self.hover_nav = None;
        self.hover_tab = None;
        self.tip_at = None;
    }
    pub(super) fn clear_tab_hover(&mut self) {
        self.hover_tab = None;
        self.tip_at = None;
    }
    pub(super) fn clear_nav_hover(&mut self) {
        self.hover_nav = None;
    }
    pub(super) fn cancel_drag(&mut self) -> bool {
        self.drag.take().is_some()
    }
    pub(super) fn is_dragging(&self) -> bool {
        self.drag.is_some()
    }
    pub(super) fn clear_preview(&mut self, window: &mut Window) {
        self.preview.clear(window);
    }
    pub(super) fn start_highlight(&mut self, index: usize) -> u64 {
        self.highlight_seq = self.highlight_seq.wrapping_add(1);
        self.highlight_tab = Some(index);
        self.highlight_at = Some(Instant::now());
        self.highlight_seq
    }
    pub(super) fn clear_highlight(&mut self) {
        self.highlight_tab = None;
        self.highlight_at = None;
    }
    pub(super) fn clear_highlight_if_seq(&mut self, seq: u64) {
        if self.highlight_seq == seq {
            self.clear_highlight();
        }
    }
    pub(super) fn begin_tab_drag(&mut self, from: usize, start: f32) {
        self.drag = Some(TabDrag {
            from,
            start,
            moving: false,
            slot: None,
        });
        self.clear_tab_hover();
    }
    pub(super) fn update_tab_drag(&mut self, next: TabDragUpdate) -> Option<Option<ViewerCommand>> {
        let drag = self.drag.as_mut()?;
        drag.update(next.x, next.y, next.width, next.split, next.count);
        drag.clamp_home_pinned(next.home_pinned);
        if next.release {
            let drag = self.drag.take().unwrap();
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
    }
    pub(super) fn begin_tab_hover(&mut self, index: usize) -> bool {
        if self.hover_tab != Some(index) {
            self.hover_tab = Some(index);
            self.tip_at = Some(Instant::now());
            true
        } else {
            false
        }
    }
    pub(super) fn end_tab_hover(&mut self, index: usize) -> bool {
        if self.hover_tab == Some(index) {
            self.clear_tab_hover();
            true
        } else {
            false
        }
    }
    pub(super) fn ready_hover_tab(&mut self, blocked: bool) -> Option<usize> {
        if blocked || self.drag.is_some() {
            self.clear_tab_hover();
        }
        self.hover_tab
            .filter(|_| tab_tip_ready(self.tip_at, Instant::now()))
    }
    pub(super) fn sync_preview_id(
        &mut self,
        id: Option<favum_application::ids::PreviewId>,
        window: &mut Window,
    ) {
        if self.preview.id != id {
            self.preview.clear(window);
            self.preview.id = id;
        }
    }
    pub(super) fn replace_preview_image(&mut self, image: Arc<RenderImage>, window: &mut Window) {
        if let Some(old) = self.preview.image.take() {
            let _ = window.drop_image(old);
        }
        self.preview.image = Some(image);
    }
    pub(super) fn on_tab_moved(&mut self, from: usize, to: usize) {
        if let Some(index) = self.highlight_tab {
            self.highlight_tab = Some(tab_strip::highlight_after_move(index, from, to));
        }
    }
    pub(super) fn on_tab_closed(&mut self, closed: usize) {
        self.highlight_tab = self
            .highlight_tab
            .and_then(|highlight| tab_strip::highlight_after_close(highlight, closed));
        if self.highlight_tab.is_none() {
            self.highlight_at = None;
        }
    }
    pub(super) fn sync_highlight(&mut self, tab_count: usize) {
        if self.highlight_tab.is_some_and(|index| {
            index >= tab_count || !tab_highlight_active(self.highlight_at, Instant::now())
        }) {
            self.clear_highlight();
        }
    }
}

impl EventEmitter<ViewerCommand> for TitleBar {}

pub(super) const HEIGHT: f32 = 36.;
const BUTTONS: [(&str, &str, Option<Step>); 4] = [
    ("\u{e700}", text::NAV_MENU, None),
    ("\u{e72b}", text::NAV_BACK, Some(Step::Back)),
    ("\u{e72a}", text::NAV_FORWARD, Some(Step::Forward)),
    ("\u{e74a}", text::NAV_UP, Some(Step::Up)),
];
pub(super) const CONTROLS: f32 = 3. * 46.;
pub(super) const SWITCHER_RESERVE: f32 = 76.;
pub(super) const DRAG: f32 = 28.;

pub(super) fn split_width(width: f32, desired: f32) -> f32 {
    desired.clamp(
        4. * 38.,
        (width - CONTROLS - SWITCHER_RESERVE - DRAG - 80.).max(4. * 38.),
    )
}

fn drag(width: f32) -> Div {
    div()
        .flex_none()
        .w(px(width))
        .h_full()
        .window_control_area(WindowControlArea::Drag)
}

fn window_controls(window: &Window) -> [Stateful<Div>; 3] {
    let max_icon = if window.is_maximized() {
        "\u{e923}"
    } else {
        "\u{e922}"
    };
    [
        (
            "window-minimize",
            WindowControlArea::Min,
            "\u{e921}",
            theme::bg_title_button_hover(),
        ),
        (
            "window-maximize",
            WindowControlArea::Max,
            max_icon,
            theme::bg_title_button_hover(),
        ),
        (
            "window-close",
            WindowControlArea::Close,
            "\u{e8bb}",
            theme::bg_close_hover(),
        ),
    ]
    .map(|(id, area, icon, color)| {
        div()
            .id(id)
            .h_full()
            .w(px(46.))
            .flex()
            .items_center()
            .justify_center()
            .font_family(theme::FONT_ICON)
            .text_size(px(10.))
            .text_color(rgb(theme::text_title_button()))
            .hover(move |b| b.bg(rgb(color)))
            .child(icon)
            .window_control_area(area)
    })
}

struct NavButton {
    index: usize,
    icon: &'static str,
    label: &'static str,
    step: Option<Step>,
}

fn nav_button(
    spec: NavButton,
    service: &ViewerService,
    title_bar: &Entity<TitleBar>,
    menu_open: bool,
    cx: &mut Context<Viewer>,
) -> (Stateful<Div>, Option<Div>) {
    let NavButton {
        index: i,
        icon,
        label,
        step,
    } = spec;
    let enabled = step.map_or(!service.view_model().is_picking(), |step| {
        service.view_model().can_navigate(step)
    });
    let mut button = div()
        .id(("nav", i))
        .font_family(theme::FONT_ICON)
        .text_size(px(15.))
        .h_full()
        .w(px(38.))
        .flex()
        .items_center()
        .justify_center()
        .text_color(rgb(if enabled {
            theme::text_title_button()
        } else {
            theme::text_title_button_disabled()
        }))
        .child(icon);
    let mut tip = None;
    if enabled {
        button = button
            .cursor_pointer()
            .hover(|b| b.bg(rgb(theme::bg_title_button_hover())))
            .on_hover(cx.listener(move |v, over: &bool, _, cx| {
                let changed = v.title_bar.update(cx, |t, _| {
                    if *over {
                        let changed = t.hover_nav != Some(i);
                        t.hover_nav = Some(i);
                        changed
                    } else if t.hover_nav == Some(i) {
                        t.hover_nav = None;
                        true
                    } else {
                        false
                    }
                });
                if changed {
                    cx.notify();
                }
            }))
            .on_click(cx.listener(move |v, _, _, cx| {
                v.title_bar.update(cx, |t, _| t.hover_nav = None);
                if let Some(step) = step {
                    v.command(ViewerCommand::Navigate(step), cx);
                } else if !v.service.view_model().is_picking() {
                    v.submenu_open = false;
                    v.menu = Some(menus::Popup::main(point(px(0.), px(HEIGHT))));
                    cx.notify();
                }
            }));
        if title_bar.read(cx).hover_nav == Some(i) && !menu_open {
            tip = Some(
                ui::tooltip()
                    .absolute()
                    .top(px(HEIGHT + 3.))
                    .left(px(i as f32 * 38.))
                    .px_2()
                    .py_1()
                    .child(label),
            );
        }
    }
    (button, tip)
}

pub(super) fn title_bar(viewer: &Viewer, window: &Window, cx: &mut Context<Viewer>) -> Div {
    let mut bar = div()
        .absolute()
        .top_0()
        .left_0()
        .right_0()
        .h(px(HEIGHT))
        .flex()
        .bg(rgb(theme::bg_base()));
    let mut tip = None;
    let menu_open = viewer.menu.is_some();
    for (index, (icon, label, step)) in BUTTONS.into_iter().enumerate() {
        let (button, nav_tip) = nav_button(
            NavButton {
                index,
                icon,
                label,
                step,
            },
            &viewer.service,
            &viewer.title_bar,
            menu_open,
            cx,
        );
        if nav_tip.is_some() {
            tip = nav_tip;
        }
        bar = bar.child(button);
    }
    let count = viewer.service.view_model().tab_count();
    let width = f32::from(window.viewport_size().width);
    let height = f32::from(window.viewport_size().height);
    let split = viewer.sidebar_split(width, cx);
    bar = bar.child(drag(split - 4. * 38.));
    if count > 0 {
        let margin = tab_margin(width, split, count);
        let size = tab_width(width, split, count);
        let step = size + margin;
        let (drag_none, hover_tab, tip_at) = {
            let tb = viewer.title_bar.read(cx);
            (tb.drag.is_none(), tb.hover_tab, tb.tip_at)
        };
        let now = Instant::now();
        let order = tab_strip::visual_tab_order(count, viewer.title_bar.read(cx).drag.as_ref());
        for index in order {
            if drag_none
                && hover_tab == Some(index)
                && tab_tip_ready(tip_at, now)
                && !menu_open
                && let Some(card) = viewer.tab_tip_card(
                    index,
                    width,
                    height,
                    split + step * index as f32,
                    size,
                    &viewer.title_bar.read(cx).preview,
                )
            {
                tip = Some(card);
            }
            bar = bar.child(viewer.tab_button(index, size, margin, cx));
        }
    }
    bar = bar.child(new_home_tab_button(
        viewer.service.view_model().is_picking(),
        viewer.title_bar.read(cx).plus_pressed,
        cx,
    ));
    let show_switcher = {
        let vm = viewer.service.view_model();
        !vm.is_picking() && !vm.is_home() && !vm.state().viewing && count > 0
    };
    bar = bar
        .child(
            div()
                .flex_1()
                .h_full()
                .window_control_area(WindowControlArea::Drag),
        )
        .children(
            show_switcher.then(|| {
                list_view_style_switcher(viewer.service.view_model().list_view_style(), cx)
            }),
        )
        .children(window_controls(window))
        .children(tip);
    bar
}

fn list_view_style_switcher(
    current: favum_domain::viewing::ListViewStyle,
    cx: &mut Context<Viewer>,
) -> Div {
    use favum_domain::viewing::ListViewStyle;
    let button =
        |id: &'static str, icon: &'static str, label: &'static str, style: ListViewStyle| {
            let active = current == style;
            div()
                .id(id)
                .w(px(28.))
                .h_full()
                .rounded(px(4.))
                .flex()
                .items_center()
                .justify_center()
                .font_family(theme::FONT_ICON)
                .text_size(px(12.))
                .cursor_pointer()
                .bg(rgb(if active {
                    theme::bg_active()
                } else {
                    theme::bg_sidebar()
                }))
                .text_color(rgb(if active {
                    theme::text_white()
                } else {
                    theme::text_muted()
                }))
                .hover(move |s| {
                    s.bg(rgb(if active {
                        theme::bg_active()
                    } else {
                        theme::bg_hover()
                    }))
                    .text_color(rgb(theme::text_primary()))
                })
                .tooltip(move |_, cx| ui::tip_view(label, cx))
                .on_click(cx.listener(move |v, _, _, cx| {
                    v.command(ViewerCommand::SetListViewStyle(style), cx);
                }))
                .child(icon)
        };
    div()
        .flex_none()
        .h_full()
        .flex()
        .items_center()
        .gap(px(8.))
        .pr(px(4.))
        .child(
            div()
                .flex()
                .items_center()
                .h(px(24.))
                .p(px(2.))
                .gap(px(2.))
                .rounded(px(theme::RADIUS_TAB))
                .bg(rgb(theme::bg_sidebar()))
                .border_1()
                .border_color(rgb(theme::border_subtle()))
                .child(button(
                    "view-style-tile",
                    "\u{f0e2}",
                    text::VIEW_TILE,
                    ListViewStyle::Tile,
                ))
                .child(button(
                    "view-style-list",
                    "\u{e8fd}",
                    text::VIEW_LIST,
                    ListViewStyle::List,
                )),
        )
        .child(
            div()
                .flex_none()
                .w(px(1.))
                .h(px(16.))
                .bg(rgb(theme::border_subtle())),
        )
}

fn new_home_tab_button(disabled: bool, pressed: bool, cx: &mut Context<Viewer>) -> Stateful<Div> {
    let mut button = div()
        .id("tab-new-home")
        .flex_none()
        .w(px(TAB_NEW))
        .h_full()
        .flex()
        .items_center()
        .justify_center()
        .font_family(theme::FONT_ICON)
        .text_size(px(12.))
        .text_color(rgb(if disabled {
            theme::text_title_button_disabled()
        } else {
            theme::text_title_button()
        }))
        .child("\u{e710}");
    if !disabled {
        if pressed {
            button = button.bg(rgb(theme::bg_title_button_pressed()));
        }
        button = button
            .cursor_pointer()
            .hover(move |s| {
                s.bg(rgb(if pressed {
                    theme::bg_title_button_pressed()
                } else {
                    theme::bg_title_button_hover()
                }))
                .text_color(rgb(theme::text_primary()))
            })
            .tooltip(|_, cx| ui::tip_view(text::NEW_TAB, cx))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|v, _, _, cx| {
                    v.title_bar.update(cx, |t, _| t.plus_pressed = true);
                    cx.notify();
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|v, _, _, cx| {
                    v.title_bar.update(cx, |t, _| t.plus_pressed = false);
                    cx.notify();
                }),
            )
            .on_hover(cx.listener(|v, over: &bool, _, cx| {
                if !*over {
                    let changed = v.title_bar.update(cx, |t, _| {
                        let was = t.plus_pressed;
                        t.plus_pressed = false;
                        was
                    });
                    if changed {
                        cx.notify();
                    }
                }
            }))
            .on_click(cx.listener(|v, _, _, cx| {
                v.title_bar.update(cx, |t, _| t.plus_pressed = false);
                v.command(ViewerCommand::NewHomeTab, cx);
            }));
    }
    button
}
