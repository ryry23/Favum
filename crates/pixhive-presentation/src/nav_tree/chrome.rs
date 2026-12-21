use super::super::*;
use super::model::NAV_ACTION_BAR;

pub(super) fn sidebar_rule() -> Div {
    div()
        .flex_none()
        .ml(px(layout::ROOT_INDENT))
        .mr_3()
        .my_1()
        .h(px(1.))
        .bg(rgb(theme::RULE))
}

pub(super) struct NavActionBarProps {
    pub(super) is_home: bool,
    pub(super) can_reveal: bool,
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
    } = props;
    let bookmark_btn = div()
        .id("nav-bookmarks-home")
        .h(px(theme::ICON_BUTTON_H))
        .px(px(6.))
        .flex()
        .items_center()
        .gap(px(5.))
        .rounded(px(theme::RADIUS_SM))
        .cursor_pointer()
        .text_size(px(11.5))
        .bg(rgb(if is_home {
            theme::BG_NAV_ACTIVE
        } else {
            theme::BG_SIDEBAR
        }))
        .text_color(rgb(if is_home {
            theme::TEXT_PRIMARY
        } else {
            theme::TEXT_NAV_ROOT
        }))
        .when(is_home, |d| d.font_weight(FontWeight::SEMIBOLD))
        .hover(|s| {
            s.bg(rgb(theme::BG_ICON_HOVER))
                .text_color(rgb(theme::TEXT_PRIMARY))
        })
        .child(icons::bookmark_icon(is_home, is_home))
        .child("ブックマーク")
        .on_click(move |_, window, cx| {
            on_open_home(window, cx);
        });
    let mut reveal_btn = ui::small_icon_button(
        "nav-reveal-current",
        theme::ICON_BUTTON_W,
        theme::ICON_BUTTON_H,
    )
    .text_color(rgb(if can_reveal {
        theme::TEXT_NAV_ROOT
    } else {
        theme::TEXT_SUBTLE
    }))
    .child(icons::glyph("\u{e81d}", 13.));
    if can_reveal {
        reveal_btn = reveal_btn
            .cursor_pointer()
            .hover(|s| {
                s.bg(rgb(theme::BG_ICON_HOVER))
                    .text_color(rgb(theme::TEXT_PRIMARY))
            })
            .on_click(move |_, window, cx| {
                on_reveal(window, cx);
            });
    }
    let collapse_btn = ui::small_icon_button(
        "nav-collapse-all",
        theme::ICON_BUTTON_W,
        theme::ICON_BUTTON_H,
    )
    .flex_col()
    .cursor_pointer()
    .text_color(rgb(theme::TEXT_NAV_ROOT))
    .hover(|s| {
        s.bg(rgb(theme::BG_ICON_HOVER))
            .text_color(rgb(theme::TEXT_PRIMARY))
    })
    .child(div().text_size(px(8.)).line_height(px(6.)).child("⌄"))
    .child(div().w(px(12.)).h(px(1.)).bg(rgb(theme::TEXT_NAV_ROOT)))
    .child(div().text_size(px(8.)).line_height(px(6.)).child("⌃"))
    .on_click(move |_, window, cx| {
        on_collapse_all(window, cx);
    });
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
        .bg(rgb(theme::BG_SIDEBAR))
        .border_b_1()
        .border_color(rgb(theme::BORDER_SUBTLE))
        .text_size(px(11.5))
        .text_color(rgb(theme::TEXT_SUBTLE))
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
