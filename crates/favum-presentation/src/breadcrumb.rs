use crate::{Viewer, icons, text, theme, ui};
use favum_application::viewing::{ViewerCommand, ViewerService};
use favum_domain::viewing::ListViewStyle;
use gpui::{
    App, Context, Div, InteractiveElement, MouseButton, ParentElement, StatefulInteractiveElement,
    Styled, Window, div, px, rgb,
};
use std::path::{Component, Path, PathBuf};

pub(super) const HEIGHT: f32 = 36.;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Segment {
    pub(super) label: String,
    pub(super) path: PathBuf,
    pub(super) current: bool,
}

fn folder_label(path: &Path) -> String {
    if let Some(name) = path.file_name().and_then(|n| n.to_str())
        && !name.is_empty()
    {
        return name.to_string();
    }
    let text = path.to_string_lossy();
    let trimmed = text.trim_end_matches(['\\', '/']);
    if trimmed.is_empty() {
        text.into_owned()
    } else {
        trimmed.to_string()
    }
}

fn strip_verbatim_prefix(path: &Path) -> &Path {
    #[cfg(windows)]
    {
        dunce::simplified(path)
    }
    #[cfg(not(windows))]
    {
        path
    }
}

pub(super) fn build_segments(root: &Path, current: &Path) -> Vec<Segment> {
    let root_norm = strip_verbatim_prefix(root);
    let current_norm = strip_verbatim_prefix(current);
    let Ok(relative) = current_norm.strip_prefix(root_norm) else {
        return Vec::new();
    };
    let mut path = root.to_path_buf();
    let mut segments = vec![Segment {
        label: folder_label(root),
        path: path.clone(),
        current: false,
    }];
    for component in relative.components() {
        if let Component::Normal(name) = component {
            path.push(name);
            segments.push(Segment {
                label: name.to_string_lossy().into_owned(),
                path: path.clone(),
                current: false,
            });
        }
    }
    if let Some(last) = segments.last_mut() {
        last.current = true;
    }
    segments
}

/// Split segments into (hidden_prefix, visible_suffix) when the estimated width exceeds `available_width`.
/// Always keeps the current folder (last segment).
pub(super) fn split_segments(
    segments: &[Segment],
    available_width: f32,
) -> (&[Segment], &[Segment]) {
    if segments.is_empty() {
        return (&[], segments);
    }
    const ASCII_CHAR_WIDTH: f32 = 7.5;
    const WIDE_CHAR_WIDTH: f32 = 13.0;
    const ITEM_PAD: f32 = 12.0;
    const SEP_WIDTH: f32 = 18.0;
    const ELLIPSIS_WIDTH: f32 = 24.0;
    const OUTER_PAD: f32 = 24.0;

    let budget = (available_width - OUTER_PAD).max(0.);
    let seg_width = |s: &Segment| {
        let chars: f32 = s
            .label
            .chars()
            .map(|c| {
                if c.is_ascii() {
                    ASCII_CHAR_WIDTH
                } else {
                    WIDE_CHAR_WIDTH
                }
            })
            .sum();
        chars + ITEM_PAD
    };
    let total: f32 = segments.iter().map(seg_width).sum::<f32>()
        + (segments.len().saturating_sub(1) as f32) * SEP_WIDTH;
    if total <= budget {
        return (&[], segments);
    }

    let mut used = seg_width(&segments[segments.len() - 1]);
    let mut start = segments.len() - 1;
    while start > 0 {
        let next = start - 1;
        let cost = seg_width(&segments[next]) + SEP_WIDTH;
        let prefix_cost = if next > 0 {
            ELLIPSIS_WIDTH + SEP_WIDTH
        } else {
            0.
        };
        if used + cost + prefix_cost > budget {
            break;
        }
        used += cost;
        start = next;
    }
    (&segments[..start], &segments[start..])
}

#[cfg(test)]
pub(super) fn visible_segments(segments: &[Segment], available_width: f32) -> (bool, &[Segment]) {
    let (hidden, shown) = split_segments(segments, available_width);
    (!hidden.is_empty(), shown)
}

pub(super) fn breadcrumb_segments(service: &ViewerService) -> Option<Vec<Segment>> {
    let vm = service.view_model();
    if vm.state().viewing || vm.is_home() {
        return None;
    }
    let root = vm.root()?;
    let current = vm.folder()?;
    let segments = build_segments(root, current);
    if segments.is_empty() {
        None
    } else {
        Some(segments)
    }
}

pub(super) struct BreadcrumbProps<'a> {
    pub(super) segments: &'a [Segment],
    pub(super) width: f32,
    pub(super) bookmarked: bool,
    pub(super) disabled: bool,
}

fn bookmark_toggle(
    target_path: PathBuf,
    bookmarked: bool,
    disabled: bool,
    on_toggle: impl Fn(PathBuf, &mut Window, &mut App) + 'static,
) -> gpui::Stateful<Div> {
    let color = if disabled {
        theme::text_disabled()
    } else if bookmarked {
        theme::sand()
    } else {
        theme::text_secondary()
    };
    let mut toggle = ui::small_icon_button("breadcrumb-bookmark-toggle", 30., 28.)
        .flex_none()
        .mr(px(2.))
        .child(icons::bookmark_icon(bookmarked, color));
    if !disabled {
        toggle = toggle
            .cursor_pointer()
            .tooltip(move |_, cx| {
                ui::tip_view(
                    if bookmarked {
                        text::BOOKMARK_REMOVE_SHORTCUT
                    } else {
                        text::BOOKMARK_ADD_SHORTCUT
                    },
                    cx,
                )
            })
            .hover(|s| s.bg(rgb(theme::bg_control_hover())))
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                on_toggle(target_path.clone(), window, cx);
            });
    }
    toggle
}

fn ellipsis_button(
    hidden: &[Segment],
    disabled: bool,
    on_ellipsis: impl Fn(gpui::Point<gpui::Pixels>, Vec<(String, PathBuf)>, &mut Window, &mut App)
    + 'static,
) -> gpui::Stateful<Div> {
    let tip = hidden
        .iter()
        .map(|s| s.label.as_str())
        .collect::<Vec<_>>()
        .join(" \u{203a} ");
    let items: Vec<(String, PathBuf)> = hidden
        .iter()
        .map(|s| (s.label.clone(), s.path.clone()))
        .collect();
    let mut ellipsis = div()
        .id("breadcrumb-ellipsis")
        .px(px(4.))
        .py(px(2.))
        .rounded(px(theme::RADIUS_SM))
        .text_color(rgb(if disabled {
            theme::text_disabled()
        } else {
            theme::text_muted()
        }))
        .child(theme::ELLIPSIS);
    if !disabled {
        ellipsis = ellipsis
            .cursor_pointer()
            .tooltip(move |_, cx| ui::tip_view(tip.clone(), cx))
            .hover(|s| {
                s.bg(rgb(theme::bg_control_hover()))
                    .text_color(rgb(theme::text_primary()))
            })
            .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                on_ellipsis(
                    gpui::point(event.position.x, px(crate::title_bar::HEIGHT + HEIGHT)),
                    items.clone(),
                    window,
                    cx,
                );
            });
    }
    ellipsis
}

pub(super) fn render_breadcrumb_view(
    props: BreadcrumbProps<'_>,
    on_toggle: impl Fn(PathBuf, &mut Window, &mut App) + 'static,
    on_ellipsis: impl Fn(gpui::Point<gpui::Pixels>, Vec<(String, PathBuf)>, &mut Window, &mut App)
    + 'static,
    on_open: impl Fn(PathBuf, &mut Window, &mut App) + Clone + 'static,
    on_background: impl Fn(PathBuf, &mut Window, &mut App) + Clone + 'static,
) -> Div {
    let BreadcrumbProps {
        segments,
        width,
        bookmarked,
        disabled,
    } = props;
    const TOGGLE_WIDTH: f32 = 32.;
    const SWITCHER_WIDTH: f32 = 76.;
    let (hidden, shown) = split_segments(segments, (width - TOGGLE_WIDTH - SWITCHER_WIDTH).max(0.));
    let current_path = segments.last().map(|s| s.path.clone());
    let mut row = div()
        .h(px(HEIGHT))
        .w_full()
        .bg(rgb(theme::bg_toolbar()))
        .border_b_1()
        .border_color(rgb(theme::border_subtle()))
        .px(px(8.))
        .flex()
        .items_center()
        .gap(px(2.))
        .text_size(px(theme::TEXT_SIZE_NAV))
        .overflow_hidden();

    if let Some(target_path) = current_path {
        row = row.child(bookmark_toggle(
            target_path,
            bookmarked,
            disabled,
            on_toggle,
        ));
    }

    if !hidden.is_empty() {
        row = row
            .child(ellipsis_button(hidden, disabled, on_ellipsis))
            .child(
                div()
                    .px(px(3.))
                    .text_color(rgb(theme::text_muted()))
                    .child("›"),
            );
    }

    for (idx, seg) in shown.iter().enumerate() {
        if idx > 0 {
            row = row.child(
                div()
                    .px(px(3.))
                    .text_color(rgb(theme::text_muted()))
                    .child("›"),
            );
        }
        if seg.current {
            row = row.child(
                div()
                    .px(px(4.))
                    .py(px(2.))
                    .text_color(rgb(theme::text_primary()))
                    .whitespace_nowrap()
                    .child(seg.label.clone()),
            );
        } else {
            let target_left = seg.path.clone();
            let target_mid = seg.path.clone();
            let mut item = div()
                .id(("breadcrumb", idx))
                .px(px(4.))
                .py(px(2.))
                .rounded(px(theme::RADIUS_SM))
                .text_color(rgb(if disabled {
                    theme::text_disabled()
                } else {
                    theme::text_secondary()
                }))
                .whitespace_nowrap();
            if !disabled {
                let on_open = on_open.clone();
                let on_background = on_background.clone();
                item = item
                    .cursor_pointer()
                    .hover(|s| {
                        s.bg(rgb(theme::bg_control_hover()))
                            .text_color(rgb(theme::text_primary()))
                    })
                    .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                        on_open(target_left.clone(), window, cx);
                    })
                    .on_mouse_down(MouseButton::Middle, move |_, window, cx| {
                        on_background(target_mid.clone(), window, cx);
                    });
            }
            row = row.child(item.child(seg.label.clone()));
        }
    }
    row
}

pub(super) fn render_breadcrumb(
    props: BreadcrumbProps<'_>,
    view_style: ListViewStyle,
    cx: &mut Context<Viewer>,
) -> Div {
    let view = cx.entity().downgrade();
    let toggle_view = view.clone();
    let ellipsis_view = view.clone();
    let open_view = view.clone();
    let bg_view = view;
    let can_act = |v: &Viewer, window: &Window| {
        v.menu.is_none() && !v.service.view_model().is_picking() && !window.is_fullscreen()
    };
    let disabled = props.disabled;
    let bar = render_breadcrumb_view(
        props,
        move |target, window, cx| {
            let _ = toggle_view.update(cx, |v, cx| {
                if !can_act(v, window) {
                    return;
                }
                cx.stop_propagation();
                v.command(ViewerCommand::ToggleBookmark(target), cx);
            });
        },
        move |pos, items, window, cx| {
            let _ = ellipsis_view.update(cx, |v, cx| {
                if !can_act(v, window) {
                    return;
                }
                cx.stop_propagation();
                v.menu = Some(crate::menus::Popup::breadcrumb_hidden(pos, items));
                v.submenu_open = false;
                cx.notify();
            });
        },
        move |target, window, cx| {
            let _ = open_view.update(cx, |v, cx| {
                if !can_act(v, window) {
                    return;
                }
                cx.stop_propagation();
                v.browser.update(cx, |b, _| b.set_reveal_tree(true));
                v.command(ViewerCommand::OpenFolder(target), cx);
            });
        },
        move |target, window, cx| {
            let _ = bg_view.update(cx, |v, cx| {
                if !can_act(v, window) {
                    return;
                }
                cx.stop_propagation();
                v.command(ViewerCommand::BackgroundFolder(target), cx);
            });
        },
    );
    bar.child(div().flex_1().min_w_0())
        .child(view_style_switcher(view_style, disabled, cx))
}

fn view_style_switcher(current: ListViewStyle, disabled: bool, cx: &mut Context<Viewer>) -> Div {
    let button =
        |id: &'static str, icon: &'static str, label: &'static str, style: ListViewStyle| {
            let active = current == style;
            let mut btn = div()
                .id(id)
                .w(px(34.))
                .h_full()
                .rounded(px(theme::RADIUS_XS))
                .flex()
                .items_center()
                .justify_center()
                .font_family(theme::FONT_ICON)
                .text_size(px(15.))
                .bg(rgb(if active {
                    theme::bg_active()
                } else {
                    theme::bg_toolbar()
                }))
                .text_color(rgb(if disabled {
                    theme::text_disabled()
                } else if active {
                    theme::text_white()
                } else {
                    theme::text_secondary()
                }))
                .child(icon);
            if !disabled {
                btn = btn
                    .cursor_pointer()
                    .hover(move |s| {
                        s.bg(rgb(if active {
                            theme::bg_active()
                        } else {
                            theme::bg_control_hover()
                        }))
                        .text_color(rgb(theme::text_primary()))
                    })
                    .tooltip(move |_, cx| ui::tip_view(label, cx))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |v, _, _, cx| {
                            cx.stop_propagation();
                            v.command(ViewerCommand::SetListViewStyle(style), cx);
                        }),
                    );
            }
            btn
        };
    div()
        .flex_none()
        .flex()
        .items_center()
        .h(px(28.))
        .p(px(2.))
        .gap(px(2.))
        .rounded(px(theme::RADIUS_SM))
        .bg(rgb(theme::bg_toolbar()))
        .border_1()
        .border_color(rgb(theme::border_subtle()))
        .child(button(
            "breadcrumb-view-tile",
            "\u{f0e2}",
            text::VIEW_TILE,
            ListViewStyle::Tile,
        ))
        .child(button(
            "breadcrumb-view-list",
            "\u{e8fd}",
            text::VIEW_LIST,
            ListViewStyle::List,
        ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_segments_returns_relative_path_from_root() {
        let root = Path::new(r"D:\写真");
        let current = Path::new(r"D:\写真\2024\旅行\京都");
        let segs = build_segments(root, current);
        assert_eq!(segs.len(), 4);
        assert_eq!(segs[0].label, "写真");
        assert_eq!(segs[0].path, PathBuf::from(r"D:\写真"));
        assert!(!segs[0].current);
        assert_eq!(segs[1].label, "2024");
        assert_eq!(segs[2].label, "旅行");
        assert_eq!(segs[3].label, "京都");
        assert!(segs[3].current);
    }

    #[test]
    fn build_segments_rejects_outside_root() {
        let root = Path::new(r"D:\写真");
        let current = Path::new(r"D:\動画\2024");
        assert!(build_segments(root, current).is_empty());
    }

    #[test]
    fn build_segments_for_root_itself_has_single_current_segment() {
        let root = Path::new(r"D:\写真");
        let segs = build_segments(root, root);
        assert_eq!(segs.len(), 1);
        assert_eq!(segs[0].label, "写真");
        assert!(segs[0].current);
    }

    #[test]
    fn visible_segments_keeps_current_and_truncates_head() {
        let root = Path::new(r"D:\写真");
        let current = Path::new(r"D:\写真\2024\旅行\京都");
        let segs = build_segments(root, current);

        let (trunc_wide, shown_wide) = visible_segments(&segs, 1000.);
        assert!(!trunc_wide);
        assert_eq!(shown_wide.len(), 4);

        let (trunc_narrow, shown_narrow) = visible_segments(&segs, 120.);
        assert!(trunc_narrow);
        assert_eq!(shown_narrow.last().map(|s| s.label.as_str()), Some("京都"));
        assert!(shown_narrow.len() < segs.len());

        let (hidden, shown) = split_segments(&segs, 120.);
        assert!(!hidden.is_empty());
        assert_eq!(hidden.len() + shown.len(), segs.len());
        assert_eq!(hidden[0].label, "写真");
    }
}
