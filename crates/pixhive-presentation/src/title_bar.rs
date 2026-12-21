use super::*;
use crate::tab_strip::{TabDrag, TabPreview, tab_margin, tab_tip_ready, tab_width};

#[derive(Default)]
pub(super) struct TitleBar {
    pub(super) drag: Option<TabDrag>,
    pub(super) hover_tab: Option<usize>,
    pub(super) preview: TabPreview,
    pub(super) tip_at: Option<Instant>,
    pub(super) hover_nav: Option<usize>,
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
}

impl EventEmitter<ViewerCommand> for TitleBar {}

pub(super) const HEIGHT: f32 = 36.;
const BUTTONS: [(&str, &str, Option<Step>); 4] = [
    ("\u{e700}", "メニュー", None),
    ("\u{e72b}", "戻る（Alt + ←）", Some(Step::Back)),
    ("\u{e72a}", "進む（Alt + →）", Some(Step::Forward)),
    ("\u{e74a}", "親フォルダへ（Backspace）", Some(Step::Up)),
];
pub(super) const CONTROLS: f32 = 3. * 46.;
pub(super) const DRAG: f32 = 28.;
pub(super) const PLUS_WIDTH: f32 = 28.;

pub(super) fn split_width(width: f32, desired: f32) -> f32 {
    desired.clamp(4. * 38., (width - CONTROLS - DRAG - 80.).max(4. * 38.))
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
            theme::BG_TITLE_BUTTON_HOVER,
        ),
        (
            "window-maximize",
            WindowControlArea::Max,
            max_icon,
            theme::BG_TITLE_BUTTON_HOVER,
        ),
        (
            "window-close",
            WindowControlArea::Close,
            "\u{e8bb}",
            theme::BG_CLOSE_HOVER,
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
            .font_family("Segoe MDL2 Assets")
            .text_size(px(10.))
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
        .font_family("Segoe MDL2 Assets")
        .text_size(px(15.))
        .h_full()
        .w(px(38.))
        .flex()
        .items_center()
        .justify_center()
        .text_color(rgb(if enabled {
            theme::TEXT_TITLE_BUTTON
        } else {
            theme::TEXT_TITLE_BUTTON_DISABLED
        }))
        .child(icon);
    let mut tip = None;
    if enabled {
        button = button
            .cursor_pointer()
            .hover(|b| b.bg(rgb(theme::BG_TITLE_BUTTON_HOVER)))
            .on_hover(cx.listener(move |v, over: &bool, _, cx| {
                v.title_bar.update(cx, |t, _| {
                    if *over {
                        t.hover_nav = Some(i);
                    } else if t.hover_nav == Some(i) {
                        t.hover_nav = None;
                    }
                });
                cx.notify();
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
        .bg(rgb(theme::BG_BASE));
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
    if count > 0 {
        let width = f32::from(window.viewport_size().width);
        let height = f32::from(window.viewport_size().height);
        let split = split_width(width, viewer.sidebar.read(cx).width());
        bar = bar.child(drag(split - 4. * 38.));
        let margin = tab_margin(width, split, count);
        let size = tab_width(width, split, count);
        let step = size + margin;
        let (drag_none, hover_tab, tip_at) = {
            let tb = viewer.title_bar.read(cx);
            (tb.drag.is_none(), tb.hover_tab, tb.tip_at)
        };
        for index in 0..count {
            if drag_none
                && hover_tab == Some(index)
                && tab_tip_ready(tip_at, Instant::now())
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
        if let Some(drag) = &viewer.title_bar.read(cx).drag
            && let Some(slot) = drag.slot
            && drag.destination() != Some(drag.from)
        {
            bar = bar.child(
                div()
                    .absolute()
                    .left(px(split + step * slot as f32 - margin / 2. - 1.))
                    .top(px(3.))
                    .w(px(2.))
                    .h(px(HEIGHT - 6.))
                    .bg(rgb(theme::SAND)),
            );
        }
    }
    bar = bar
        .child(
            div()
                .id("tab-new")
                .flex_none()
                .w(px(PLUS_WIDTH))
                .h(px(28.))
                .my(px(4.))
                .ml(px(2.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(theme::RADIUS_UI))
                .font_family("Segoe MDL2 Assets")
                .text_size(px(12.))
                .text_color(rgb(theme::TEXT_MUTED))
                .hover(|s| {
                    s.bg(rgb(theme::BG_HOVER))
                        .text_color(rgb(theme::TEXT_PRIMARY))
                })
                .cursor_pointer()
                .child("\u{e710}")
                .on_click(cx.listener(|v, _, _, cx| {
                    if !v.service.view_model().is_picking() {
                        v.command(ViewerCommand::NewHomeTab, cx);
                    }
                })),
        )
        .child(
            div()
                .flex_1()
                .h_full()
                .window_control_area(WindowControlArea::Drag),
        )
        .children(window_controls(window))
        .children(tip);
    bar
}
