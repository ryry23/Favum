use super::super::*;
use super::parts::*;
use std::path::PathBuf;

pub(super) fn recent_submenu(
    recent: Vec<PathBuf>,
    x: f32,
    y: f32,
    w: f32,
    cx: &mut Context<Viewer>,
) -> Option<Stateful<Div>> {
    if recent.is_empty() {
        return None;
    }
    let right = (w - (x + RECENT_MENU)).max(0.);
    let (left, sub_w) = if right >= 180. {
        (x + RECENT_MENU, right.min(640.))
    } else {
        let sub_w = x.clamp(180., 640.);
        ((x - sub_w).max(0.), sub_w)
    };
    let mut sub = panel_width(left, y + 36., sub_w)
        .id("recent-submenu")
        .max_h(px(360.))
        .overflow_y_scroll();
    for (index, path) in recent.into_iter().enumerate() {
        let open = path.clone();
        sub = sub.child(recent_row(("recent", index), wrapped_path(&path)).on_click(
            cx.listener(move |v, _, _, cx| v.command(ViewerCommand::OpenRecent(open.clone()), cx)),
        ));
    }
    Some(sub)
}

pub(super) struct DisplayModeMenuProps {
    pub(super) current: DisplayMode,
    pub(super) spread_cover: bool,
    pub(super) x: f32,
    pub(super) y: f32,
    pub(super) w: f32,
}

pub(super) fn show_licenses_item(main_menu: bool) -> bool {
    main_menu
}

pub(super) fn shortcut_hint(label: &'static str) -> Div {
    div()
        .pl_4()
        .text_xs()
        .text_color(rgb(theme::text_muted()))
        .child(label)
}

pub(super) fn check_row(
    id: &'static str,
    mark: &'static str,
    label: &'static str,
) -> Stateful<Div> {
    item(id, "").child(
        div()
            .flex_1()
            .flex()
            .items_center()
            .child(
                div()
                    .w(px(18.))
                    .flex_none()
                    .text_color(rgb(theme::sand()))
                    .child(mark),
            )
            .child(label),
    )
}

pub(super) fn display_mode_submenu(props: DisplayModeMenuProps, cx: &mut Context<Viewer>) -> Div {
    let DisplayModeMenuProps {
        current,
        spread_cover,
        x,
        y,
        w,
    } = props;
    let sub_w = 220.;
    let left = if x + 180. + sub_w <= w {
        x + 180.
    } else {
        (x - sub_w).max(0.)
    };
    let mut sub = panel_width(left, y, sub_w);
    for (id, label, mode) in [
        ("single", text::DISPLAY_SINGLE, DisplayMode::Single),
        ("to-left", text::DISPLAY_TO_LEFT, DisplayMode::ToLeft),
        ("to-right", text::DISPLAY_TO_RIGHT, DisplayMode::ToRight),
    ] {
        let mark = if current == mode { "●" } else { "○" };
        sub = sub.child(check_row(id, mark, label).on_click(
            cx.listener(move |v, _, _, cx| v.command(ViewerCommand::SetDisplayMode(mode), cx)),
        ));
    }
    let check = if spread_cover { "✓" } else { "" };
    sub = sub.child(separator()).child(
        check_row("spread-cover", check, text::SPREAD_COVER)
            .child(shortcut_hint("0"))
            .on_click(cx.listener(move |v, _, _, cx| {
                v.command(ViewerCommand::SetSpreadCover(!spread_cover), cx)
            })),
    );
    sub
}
