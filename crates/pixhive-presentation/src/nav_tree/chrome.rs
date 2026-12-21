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

pub(super) fn nav_action_bar(
    is_home: bool,
    can_reveal: bool,
    cx: &mut Context<Viewer>,
) -> AnyElement {
    let bookmark_btn = div()
        .id("nav-bookmarks-home")
        .h(px(20.))
        .px(px(6.))
        .flex()
        .items_center()
        .gap(px(5.))
        .rounded(px(theme::RADIUS_CARD))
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
        .on_click(cx.listener(|v, _, _, cx| {
            cx.stop_propagation();
            v.command(ViewerCommand::OpenHome, cx);
        }));
    let mut reveal_btn = div()
        .id("nav-reveal-current")
        .w(px(24.))
        .h(px(20.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(theme::RADIUS_CARD))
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
            .on_click(cx.listener(|v, _, _, cx| {
                cx.stop_propagation();
                v.browser.update(cx, |b, _| b.set_reveal_tree(true));
                v.command(ViewerCommand::RevealCurrentFolder, cx);
            }));
    }
    let collapse_btn = div()
        .id("nav-collapse-all")
        .w(px(24.))
        .h(px(20.))
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .rounded(px(theme::RADIUS_CARD))
        .cursor_pointer()
        .text_color(rgb(theme::TEXT_NAV_ROOT))
        .hover(|s| {
            s.bg(rgb(theme::BG_ICON_HOVER))
                .text_color(rgb(theme::TEXT_PRIMARY))
        })
        .child(div().text_size(px(8.)).line_height(px(6.)).child("⌄"))
        .child(div().w(px(12.)).h(px(1.)).bg(rgb(theme::TEXT_NAV_ROOT)))
        .child(div().text_size(px(8.)).line_height(px(6.)).child("⌃"))
        .on_click(cx.listener(|v, _, _, cx| {
            cx.stop_propagation();
            v.browser.update(cx, |b, _| b.set_tree_offset(0.));
            v.command(ViewerCommand::CollapseAllBranches, cx);
        }));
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
