use super::super::*;
use super::model::{NAV_ACTION_BAR, NAV_RAIL_WIDTH};

pub(super) struct NavActionBarProps {
    pub(super) can_reveal: bool,
    pub(super) disabled: bool,
}

fn reveal_button(
    id: &'static str,
    can_reveal: bool,
    on_reveal: impl Fn(&mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let mut btn = ui::small_icon_button(id, theme::ICON_BUTTON_W, theme::ICON_BUTTON_H)
        .text_color(rgb(if can_reveal {
            theme::text_icon()
        } else {
            theme::text_subtle()
        }))
        .child(icons::glyph("\u{e81d}", 13.));
    if can_reveal {
        btn = btn
            .cursor_pointer()
            .tooltip(|_, cx| ui::tip_view(text::NAV_REVEAL_CURRENT, cx))
            .hover(|s| {
                s.bg(rgb(theme::bg_icon_hover()))
                    .text_color(rgb(theme::text_primary()))
            })
            .on_click(move |_, window, cx| {
                on_reveal(window, cx);
            });
    }
    btn
}

fn collapse_all_button(
    id: &'static str,
    disabled: bool,
    on_collapse_all: impl Fn(&mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let mut btn = ui::small_icon_button(id, theme::ICON_BUTTON_W, theme::ICON_BUTTON_H)
        .text_color(rgb(if disabled {
            theme::text_subtle()
        } else {
            theme::text_icon()
        }))
        .child(icons::glyph("\u{f165}", 12.));
    if !disabled {
        btn = btn
            .cursor_pointer()
            .tooltip(|_, cx| ui::tip_view(text::NAV_COLLAPSE_ALL, cx))
            .hover(|s| {
                s.bg(rgb(theme::bg_icon_hover()))
                    .text_color(rgb(theme::text_primary()))
            })
            .on_click(move |_, window, cx| {
                on_collapse_all(window, cx);
            });
    }
    btn
}

pub(super) fn render_nav_action_bar(
    props: NavActionBarProps,
    on_reveal: impl Fn(&mut Window, &mut App) + 'static,
    on_collapse_all: impl Fn(&mut Window, &mut App) + 'static,
    on_collapse_sidebar: impl Fn(&mut Window, &mut App) + 'static,
) -> AnyElement {
    let NavActionBarProps {
        can_reveal,
        disabled,
    } = props;
    let can_reveal = can_reveal && !disabled;
    let reveal_btn = reveal_button("nav-reveal-current", can_reveal, on_reveal);
    let collapse_btn = collapse_all_button("nav-collapse-all", disabled, on_collapse_all);
    let mut hide_btn = ui::small_icon_button(
        "nav-collapse-sidebar",
        theme::ICON_BUTTON_W,
        theme::ICON_BUTTON_H,
    )
    .text_size(px(13.))
    .text_color(rgb(if disabled {
        theme::text_subtle()
    } else {
        theme::text_icon()
    }))
    .child("«");
    if !disabled {
        hide_btn = hide_btn
            .cursor_pointer()
            .tooltip(|_, cx| ui::tip_view(text::SIDEBAR_HIDE, cx))
            .hover(|s| {
                s.bg(rgb(theme::bg_icon_hover()))
                    .text_color(rgb(theme::text_primary()))
            })
            .on_click(move |_, window, cx| {
                on_collapse_sidebar(window, cx);
            });
    }
    div()
        .id("nav-action-bar")
        .flex_none()
        .h(px(NAV_ACTION_BAR))
        .w_full()
        .pl(px(layout::ROOT_INDENT))
        .pr_2()
        .flex()
        .items_center()
        .justify_end()
        .bg(rgb(theme::bg_sidebar()))
        .border_b_1()
        .border_color(rgb(theme::border_subtle()))
        .text_size(px(11.5))
        .text_color(rgb(theme::text_subtle()))
        .child(
            div()
                .flex()
                .items_center()
                .gap_1()
                .child(reveal_btn)
                .child(collapse_btn)
                .child(hide_btn),
        )
        .into_any_element()
}

pub(super) fn nav_action_bar(
    can_reveal: bool,
    disabled: bool,
    cx: &mut Context<Viewer>,
) -> AnyElement {
    let view = cx.entity().downgrade();
    let reveal_view = view.clone();
    let collapse_view = view.clone();
    let hide_view = view;
    render_nav_action_bar(
        NavActionBarProps {
            can_reveal,
            disabled,
        },
        move |_, cx| {
            let _ = reveal_view.update(cx, |v, cx| {
                cx.stop_propagation();
                v.browser.update(cx, |b, _| b.set_reveal_tree(true));
                v.command(ViewerCommand::RevealCurrentFolder, cx);
            });
        },
        move |_, cx| {
            let _ = collapse_view.update(cx, |v, cx| {
                cx.stop_propagation();
                v.browser.update(cx, |b, _| b.set_tree_offset(0.));
                v.command(ViewerCommand::CollapseAllBranches, cx);
            });
        },
        move |_, cx| {
            let _ = hide_view.update(cx, |v, cx| {
                cx.stop_propagation();
                v.command(ViewerCommand::ToggleSidebar, cx);
            });
        },
    )
}

pub(super) struct NavRailProps {
    pub(super) can_reveal: bool,
    pub(super) disabled: bool,
    pub(super) folder_tooltip: String,
}

pub(super) fn render_nav_rail(
    props: NavRailProps,
    on_reveal: impl Fn(&mut Window, &mut App) + 'static,
    on_collapse_all: impl Fn(&mut Window, &mut App) + 'static,
    on_expand_sidebar: impl Fn(&mut Window, &mut App) + 'static,
    on_folder_click: impl Fn(&mut Window, &mut App) + 'static,
) -> AnyElement {
    let NavRailProps {
        can_reveal,
        disabled,
        folder_tooltip,
    } = props;
    let can_reveal = can_reveal && !disabled;
    let mut show_btn = ui::small_icon_button(
        "nav-expand-sidebar",
        theme::ICON_BUTTON_W,
        theme::ICON_BUTTON_H,
    )
    .text_size(px(13.))
    .text_color(rgb(if disabled {
        theme::text_subtle()
    } else {
        theme::text_icon()
    }))
    .child("»");
    if !disabled {
        show_btn = show_btn
            .cursor_pointer()
            .tooltip(|_, cx| ui::tip_view(text::SIDEBAR_SHOW, cx))
            .hover(|s| {
                s.bg(rgb(theme::bg_icon_hover()))
                    .text_color(rgb(theme::text_primary()))
            })
            .on_click(move |_, window, cx| {
                on_expand_sidebar(window, cx);
            });
    }
    let reveal_btn = reveal_button("nav-rail-reveal-current", can_reveal, on_reveal);
    let collapse_btn = collapse_all_button("nav-rail-collapse-all", disabled, on_collapse_all);
    let mut folder_btn = ui::small_icon_button(
        "nav-rail-folder",
        theme::ICON_BUTTON_W,
        theme::ICON_BUTTON_H,
    )
    .child(icons::folder_icon(false, false));
    if !disabled {
        folder_btn = folder_btn
            .cursor_pointer()
            .tooltip(move |_, cx| ui::tip_view(folder_tooltip.clone(), cx))
            .hover(|s| s.bg(rgb(theme::bg_icon_hover())))
            .on_click(move |_, window, cx| {
                on_folder_click(window, cx);
            });
    }
    div()
        .id("nav-rail")
        .absolute()
        .left_0()
        .top(px(title_bar::HEIGHT))
        .bottom_0()
        .w(px(NAV_RAIL_WIDTH))
        .py_1()
        .flex()
        .flex_col()
        .items_center()
        .gap_1()
        .bg(rgb(theme::bg_sidebar()))
        .child(show_btn)
        .child(
            div()
                .flex_none()
                .w(px(20.))
                .h(px(1.))
                .bg(rgb(theme::border_subtle())),
        )
        .child(reveal_btn)
        .child(collapse_btn)
        .child(folder_btn)
        .into_any_element()
}

pub(super) fn nav_rail(
    can_reveal: bool,
    disabled: bool,
    folder_tooltip: String,
    cx: &mut Context<Viewer>,
) -> AnyElement {
    let view = cx.entity().downgrade();
    let reveal_view = view.clone();
    let collapse_view = view.clone();
    let expand_view = view.clone();
    let folder_view = view;
    render_nav_rail(
        NavRailProps {
            can_reveal,
            disabled,
            folder_tooltip,
        },
        move |_, cx| {
            let _ = reveal_view.update(cx, |v, cx| {
                cx.stop_propagation();
                v.browser.update(cx, |b, _| b.set_reveal_tree(true));
                v.command(ViewerCommand::RevealCurrentFolder, cx);
            });
        },
        move |_, cx| {
            let _ = collapse_view.update(cx, |v, cx| {
                cx.stop_propagation();
                v.browser.update(cx, |b, _| b.set_tree_offset(0.));
                v.command(ViewerCommand::CollapseAllBranches, cx);
            });
        },
        move |_, cx| {
            let _ = expand_view.update(cx, |v, cx| {
                cx.stop_propagation();
                v.command(ViewerCommand::ToggleSidebar, cx);
            });
        },
        move |_, cx| {
            let _ = folder_view.update(cx, |v, cx| {
                cx.stop_propagation();
                v.command(ViewerCommand::ToggleSidebar, cx);
            });
        },
    )
}
