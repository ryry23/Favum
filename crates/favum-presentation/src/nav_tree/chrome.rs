use super::super::*;
use super::model::NAV_ACTION_BAR;

pub(super) struct NavActionBarProps {
    pub(super) can_reveal: bool,
    pub(super) disabled: bool,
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
    let mut reveal_btn = ui::small_icon_button(
        "nav-reveal-current",
        theme::ICON_BUTTON_W,
        theme::ICON_BUTTON_H,
    )
    .text_color(rgb(if can_reveal {
        theme::text_icon()
    } else {
        theme::text_subtle()
    }))
    .child(icons::glyph("\u{e81d}", 13.));
    if can_reveal {
        reveal_btn = reveal_btn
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
    let mut collapse_btn = ui::small_icon_button(
        "nav-collapse-all",
        theme::ICON_BUTTON_W,
        theme::ICON_BUTTON_H,
    )
    .text_color(rgb(if disabled {
        theme::text_subtle()
    } else {
        theme::text_icon()
    }))
    .child(icons::glyph("\u{f165}", 12.));
    if !disabled {
        collapse_btn = collapse_btn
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
