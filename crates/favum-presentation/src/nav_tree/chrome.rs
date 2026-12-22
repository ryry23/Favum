use super::super::*;
use super::model::NAV_ACTION_BAR;

pub(super) struct NavActionBarProps {
    pub(super) is_home: bool,
    pub(super) can_reveal: bool,
    pub(super) disabled: bool,
}

pub(super) fn render_nav_action_bar(
    props: NavActionBarProps,
    on_open_home: impl Fn(&mut Window, &mut App) + 'static,
    on_reveal: impl Fn(&mut Window, &mut App) + 'static,
    on_collapse_all: impl Fn(&mut Window, &mut App) + 'static,
) -> AnyElement {
    let NavActionBarProps {
        is_home,
        can_reveal,
        disabled,
    } = props;
    let can_reveal = can_reveal && !disabled;
    let mut bookmark_btn = div()
        .id("nav-bookmarks-home")
        .h(px(theme::ICON_BUTTON_H))
        .px(px(6.))
        .flex()
        .items_center()
        .gap(px(5.))
        .rounded(px(theme::RADIUS_SM))
        .text_size(px(11.5))
        .bg(rgb(if is_home && !disabled {
            theme::bg_nav_active()
        } else {
            theme::bg_sidebar()
        }))
        .text_color(rgb(if disabled {
            theme::text_subtle()
        } else if is_home {
            theme::text_primary()
        } else {
            theme::text_nav_root()
        }))
        .when(is_home && !disabled, |d| {
            d.font_weight(FontWeight::SEMIBOLD)
        })
        .child(icons::bookmark_icon(
            is_home && !disabled,
            is_home && !disabled,
        ))
        .child("ブックマーク");
    if !disabled {
        bookmark_btn = bookmark_btn
            .cursor_pointer()
            .hover(|s| {
                s.bg(rgb(theme::bg_icon_hover()))
                    .text_color(rgb(theme::text_primary()))
            })
            .tooltip(|_, cx| ui::tip_view("ホーム（ブックマークとライブラリ）", cx))
            .on_click(move |_, window, cx| {
                on_open_home(window, cx);
            });
    }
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
            .tooltip(|_, cx| ui::tip_view("現在のフォルダへ移動", cx))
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
            .tooltip(|_, cx| ui::tip_view("すべて閉じる", cx))
            .hover(|s| {
                s.bg(rgb(theme::bg_icon_hover()))
                    .text_color(rgb(theme::text_primary()))
            })
            .on_click(move |_, window, cx| {
                on_collapse_all(window, cx);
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
        .justify_between()
        .bg(rgb(theme::bg_sidebar()))
        .border_b_1()
        .border_color(rgb(theme::border_subtle()))
        .text_size(px(11.5))
        .text_color(rgb(theme::text_subtle()))
        .child(bookmark_btn)
        .child(
            div()
                .flex()
                .items_center()
                .gap_1()
                .child(reveal_btn)
                .child(collapse_btn),
        )
        .into_any_element()
}

pub(super) fn nav_action_bar(
    is_home: bool,
    can_reveal: bool,
    disabled: bool,
    cx: &mut Context<Viewer>,
) -> AnyElement {
    let view = cx.entity().downgrade();
    let home_view = view.clone();
    let reveal_view = view.clone();
    let collapse_view = view;
    render_nav_action_bar(
        NavActionBarProps {
            is_home,
            can_reveal,
            disabled,
        },
        move |_, cx| {
            let _ = home_view.update(cx, |v, cx| {
                cx.stop_propagation();
                v.command(ViewerCommand::OpenHome, cx);
            });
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
    )
}
