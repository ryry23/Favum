// 一覧画面のフォルダツリー（行生成・表示範囲・追従・描画）が同じ NavRow と定数を共有するため1ファイルにまとめている。
use super::*;
use pixhive_application::viewing::NavGroup;
use std::path::{Path, PathBuf};

const NAV_HEADING: f32 = 36.;
const NAV_ROW: f32 = 28.;
const NAV_BREAK: f32 = 18.;
const NAV_RULE: f32 = 9.;
const NAV_STICKY_MAX: usize = 5;

fn reveal_nav_offset(offset: f32, y: f32, row_height: f32, nav_height: f32) -> f32 {
    if y < offset {
        y
    } else if y + row_height > offset + nav_height {
        y + row_height - nav_height
    } else {
        offset
    }
}

fn tree_name_command(path: PathBuf) -> ViewerCommand {
    ViewerCommand::OpenFolder(path)
}
fn tree_toggle_command(group: NavGroup, path: PathBuf) -> ViewerCommand {
    ViewerCommand::ToggleBranch { group, path }
}

#[derive(Clone)]
enum NavRow {
    Heading(NavGroup),
    Root {
        group: NavGroup,
        index: usize,
        path: PathBuf,
    },
    Folder {
        group: NavGroup,
        origin: PathBuf,
        path: PathBuf,
        depth: usize,
    },
    Break,
    Rule,
}
impl NavRow {
    fn height(&self) -> f32 {
        match self {
            Self::Heading(_) => NAV_HEADING,
            Self::Break => NAV_BREAK,
            Self::Rule => NAV_RULE,
            Self::Root { .. } | Self::Folder { .. } => NAV_ROW,
        }
    }
    fn sticky_level(&self) -> Option<usize> {
        match self {
            Self::Heading(_) => Some(0),
            Self::Root { .. } => Some(1),
            Self::Folder { depth, .. } => Some(1 + depth),
            Self::Break | Self::Rule => None,
        }
    }
}

fn sticky_nav_indices(
    rows: &[NavRow],
    heights: &[f32],
    offset: f32,
    max_rows: usize,
) -> Vec<usize> {
    if offset <= 0. || max_rows == 0 || rows.is_empty() {
        return Vec::new();
    }
    let mut y = 0.;
    let mut ancestors: Vec<(usize, usize)> = Vec::new();
    for (i, (row, height)) in rows.iter().zip(heights.iter()).enumerate() {
        if y + height > offset {
            let Some(level) = row.sticky_level() else {
                return Vec::new();
            };
            while ancestors.last().is_some_and(|(l, _)| *l >= level) {
                ancestors.pop();
            }
            let start = ancestors.len().saturating_sub(max_rows);
            return ancestors[start..].iter().map(|(_, idx)| *idx).collect();
        }
        match row.sticky_level() {
            Some(level) => {
                while ancestors.last().is_some_and(|(l, _)| *l >= level) {
                    ancestors.pop();
                }
                ancestors.push((level, i));
            }
            None => {
                if matches!(row, NavRow::Break) {
                    ancestors.clear();
                } else {
                    while ancestors.last().is_some_and(|(l, _)| *l >= 1) {
                        ancestors.pop();
                    }
                }
            }
        }
        y += height;
    }
    Vec::new()
}

fn find_active_nav_row(
    rows: &[NavRow],
    active_group: NavGroup,
    active_origin: &Path,
    active_folder: &Path,
) -> Option<(f32, f32)> {
    let mut y = 0.;
    for row in rows {
        let hit = match row {
            NavRow::Root { group, path, .. } => {
                *group == active_group
                    && path.as_path() == active_origin
                    && path.as_path() == active_folder
            }
            NavRow::Folder {
                group,
                origin,
                path,
                ..
            } => {
                *group == active_group
                    && origin.as_path() == active_origin
                    && path.as_path() == active_folder
            }
            _ => false,
        };
        if hit {
            return Some((y, row.height()));
        }
        y += row.height();
    }
    None
}

fn visible_nav(heights: &[f32], view: f32, offset: &mut f32) -> std::ops::Range<usize> {
    let total: f32 = heights.iter().sum();
    *offset = offset.clamp(0., (total - view).max(0.));
    let mut y = 0.;
    let mut start = heights.len();
    let mut end = heights.len();
    for (i, height) in heights.iter().enumerate() {
        if y + height > *offset && start == heights.len() {
            start = i;
        }
        y += height;
        if y >= *offset + view {
            end = i + 1;
            break;
        }
    }
    start.min(heights.len())..end.min(heights.len())
}

fn sidebar_rule() -> Div {
    div()
        .flex_none()
        .ml(px(8. + sidebar::ROOT_INDENT))
        .mr_3()
        .my_1()
        .h(px(1.))
        .bg(rgb(sidebar::RULE))
}
fn section_break() -> Div {
    div()
        .flex_none()
        .w_full()
        .py(px(8.))
        .child(div().h(px(2.)).w_full().bg(rgb(theme::BG_DROP_INDICATOR)))
}

impl Viewer {
    fn collect_tree(
        &mut self,
        group: NavGroup,
        origin: &PathBuf,
        path: PathBuf,
        depth: usize,
        rows: &mut Vec<NavRow>,
    ) {
        if depth > 64 {
            return;
        }
        rows.push(NavRow::Folder {
            group,
            origin: origin.clone(),
            path: path.clone(),
            depth,
        });
        if self.service.view_model().is_expanded(group, origin, &path) {
            self.service.ensure_tree(path.clone());
            for child in self.service.view_model().tree_folders(&path) {
                self.collect_tree(group, origin, child, depth + 1, rows);
            }
        }
    }
    fn nav_rows(&mut self) -> Vec<NavRow> {
        let mut rows = Vec::new();
        let opened: Vec<_> = self.service.view_model().opened().cloned().collect();
        let favorites: Vec<_> = self.service.view_model().favorites().cloned().collect();
        if opened.is_empty() && favorites.is_empty() {
            return rows;
        }
        rows.push(NavRow::Heading(NavGroup::Favorites));
        if self.service.view_model().group_open(NavGroup::Favorites) {
            for (index, path) in favorites.iter().enumerate() {
                rows.push(NavRow::Root {
                    group: NavGroup::Favorites,
                    index,
                    path: path.clone(),
                });
                if self
                    .service
                    .view_model()
                    .is_expanded(NavGroup::Favorites, path, path)
                {
                    self.service.ensure_tree(path.clone());
                    for child in self.service.view_model().tree_folders(path) {
                        self.collect_tree(NavGroup::Favorites, path, child, 1, &mut rows);
                    }
                }
            }
        }
        if !favorites.is_empty() && !opened.is_empty() {
            rows.push(NavRow::Break);
        }
        if !opened.is_empty() {
            rows.push(NavRow::Heading(NavGroup::Opened));
            if self.service.view_model().group_open(NavGroup::Opened) {
                let several = opened.len() > 1;
                for (index, path) in opened.iter().enumerate() {
                    rows.push(NavRow::Root {
                        group: NavGroup::Opened,
                        index,
                        path: path.clone(),
                    });
                    if self
                        .service
                        .view_model()
                        .is_expanded(NavGroup::Opened, path, path)
                    {
                        self.service.ensure_tree(path.clone());
                        for child in self.service.view_model().tree_folders(path) {
                            self.collect_tree(NavGroup::Opened, path, child, 1, &mut rows);
                        }
                    }
                    if several && index + 1 < opened.len() {
                        rows.push(NavRow::Rule);
                    }
                }
            }
        }
        rows
    }
    fn tree_row_toggle(
        &self,
        group: NavGroup,
        origin: &Path,
        path: &Path,
        sticky: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let vm = self.service.view_model();
        let pending = vm.tree_pending(path);
        if pending {
            return div()
                .w(px(23.))
                .flex()
                .justify_center()
                .child("…")
                .into_any_element();
        }
        let known_empty = vm.tree_known(path) && vm.tree_folders(&path.to_path_buf()).is_empty();
        if known_empty {
            return div().w(px(23.)).into_any_element();
        }
        let open = vm.is_expanded(group, origin, path);
        let toggle = path.to_path_buf();
        div()
            .id((
                "toggle",
                sidebar::nav_id(
                    if sticky { "sticky-toggle" } else { "toggle" },
                    group,
                    origin,
                    path,
                ),
            ))
            .w(px(23.))
            .h_full()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(4.))
            .text_color(rgb(theme::TEXT_SUBTLE))
            .hover(|s| {
                s.bg(rgb(theme::BG_ICON_HOVER))
                    .text_color(rgb(theme::TEXT_PRIMARY))
            })
            .cursor_pointer()
            .child(if open { "▾" } else { "▸" })
            .on_click(cx.listener(move |v, _, _, cx| {
                cx.stop_propagation();
                v.command(tree_toggle_command(group, toggle.clone()), cx);
            }))
            .into_any_element()
    }
    fn tree_row(
        &self,
        group: NavGroup,
        origin: PathBuf,
        path: PathBuf,
        depth: usize,
        sticky: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let active_target = self.active_nav_target();
        let active = sidebar::is_nav_selected(active_target.as_ref(), group, &origin, &path);
        let name = path
            .file_name()
            .unwrap_or(path.as_os_str())
            .to_string_lossy()
            .into_owned();
        let display_name = match sidebar::split_bracket_prefix(&name) {
            Some((_, body)) => body.to_owned(),
            None => name,
        };
        let select = path.clone();
        let row_kind = if sticky {
            "sticky-tree-row"
        } else {
            "tree-row"
        };
        let mut row = div()
            .id(("tree-row", sidebar::nav_id(row_kind, group, &origin, &path)))
            .flex()
            .relative()
            .flex_none()
            .h(px(NAV_ROW))
            .w_full()
            .pl(px(sidebar::ROOT_INDENT + depth as f32 * 14.))
            .bg(rgb(sidebar::nav_bg(group, active)))
            .hover(|s| {
                if active {
                    s
                } else {
                    s.bg(rgb(theme::BG_NAV_HOVER))
                }
            })
            .text_size(px(13.))
            .text_color(rgb(if active {
                theme::TEXT_PRIMARY
            } else {
                theme::TEXT_NAV_CHILD
            }))
            .when(active, |d| d.font_weight(FontWeight::SEMIBOLD))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener({
                    let folder = path.clone();
                    move |v, event: &MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        if !v.service.view_model().is_picking() {
                            v.menu = Some(menus::Popup {
                                main_menu: false,
                                position: event.position,
                                target: Some(menus::MenuTarget::TreeFolder(folder.clone())),
                            });
                            v.submenu_open = false;
                            cx.notify();
                        }
                    }
                }),
            )
            .items_center();
        if active {
            row = row.child(
                div()
                    .absolute()
                    .left_0()
                    .top_0()
                    .bottom_0()
                    .w(px(2.))
                    .bg(rgb(sidebar::SAND)),
            );
        }
        row = row
            .child(
                div()
                    .absolute()
                    .left(px(sidebar::ROOT_LINE_LEFT))
                    .top_0()
                    .bottom_0()
                    .w(px(1.))
                    .bg(rgb(sidebar::rule_color(group))),
            )
            .child(self.tree_row_toggle(group, &origin, &path, sticky, cx));
        let folder_kind = if sticky { "sticky-folder" } else { "folder" };
        row.child(
            div()
                .id((
                    "folder",
                    sidebar::nav_id(folder_kind, group, &origin, &path),
                ))
                .on_mouse_down(
                    MouseButton::Middle,
                    cx.listener({
                        let target = select.clone();
                        move |v, _, _, cx| {
                            cx.stop_propagation();
                            v.command(ViewerCommand::BackgroundFolder(target.clone()), cx);
                        }
                    }),
                )
                .flex_1()
                .truncate()
                .cursor_pointer()
                .child(sidebar::folder_icon(false, active).mr_2())
                .flex()
                .items_center()
                .h_full()
                .min_w_0()
                .child(div().min_w_0().truncate().child(display_name))
                .on_click(cx.listener(move |v, _, _, cx| {
                    if !v.service.view_model().is_picking() {
                        v.command(tree_name_command(select.clone()), cx);
                    }
                })),
        )
        .into_any_element()
    }
    fn render_nav_row(&self, row: NavRow, sticky: bool, cx: &mut Context<Self>) -> AnyElement {
        match row {
            NavRow::Heading(group) => self.group_heading(group, sticky, cx),
            NavRow::Root {
                group: NavGroup::Favorites,
                index,
                path,
            } => self.favorite_row(index, path, sticky, cx),
            NavRow::Root { index, path, .. } => self.opened_row(index, path, sticky, cx),
            NavRow::Folder {
                group,
                origin,
                path,
                depth,
            } => self.tree_row(group, origin, path, depth, sticky, cx),
            NavRow::Break => section_break().into_any_element(),
            NavRow::Rule => sidebar_rule().into_any_element(),
        }
    }
    pub(super) fn nav_tree_panel(
        &mut self,
        w: f32,
        h: f32,
        cx: &mut Context<Self>,
    ) -> Option<(AnyElement, AnyElement, f32)> {
        let nav = self.nav_rows();
        if nav.is_empty() {
            return None;
        }
        let nav_height = (h - title_bar::HEIGHT).max(0.);
        let heights: Vec<_> = nav.iter().map(NavRow::height).collect();
        if self.browser.read(cx).reveal_tree() {
            if let Some((active_group, active_origin, active_folder)) = self.active_nav_target()
                && let Some((y, row_height)) =
                    find_active_nav_row(&nav, active_group, &active_origin, &active_folder)
            {
                self.browser.update(cx, |b, _| {
                    let next = reveal_nav_offset(b.tree_offset(), y, row_height, nav_height);
                    b.set_tree_offset(next);
                });
            }
            self.browser.update(cx, |b, _| b.set_reveal_tree(false));
        }
        let range = self.browser.update(cx, |b, _| {
            let mut offset = b.tree_offset();
            let range = visible_nav(&heights, nav_height, &mut offset);
            b.set_tree_offset(offset);
            range
        });
        let tree_offset = self.browser.read(cx).tree_offset();
        let sticky_elements: Vec<_> =
            sticky_nav_indices(&nav, &heights, tree_offset, NAV_STICKY_MAX)
                .into_iter()
                .filter_map(|idx| {
                    let row = nav.get(idx)?.clone();
                    if matches!(row, NavRow::Break | NavRow::Rule) {
                        return None;
                    }
                    Some(self.render_nav_row(row, true, cx))
                })
                .collect();
        let mut top = heights.iter().take(range.start).sum::<f32>() - tree_offset;
        let mut drawn = Vec::new();
        for row in nav.into_iter().skip(range.start).take(range.len()) {
            let height = row.height();
            let element = self.render_nav_row(row, false, cx);
            drawn.push(
                div()
                    .absolute()
                    .top(px(top))
                    .left_0()
                    .right_0()
                    .h(px(height))
                    .child(element)
                    .into_any_element(),
            );
            top += height;
        }
        let split = title_bar::split_width(w, self.sidebar.read(cx).width());
        let mut tree = div()
            .id("tree")
            .absolute()
            .top(px(title_bar::HEIGHT))
            .bottom_0()
            .w(px(split))
            .bg(rgb(theme::BG_NAV_OPENED))
            .text_size(px(13.))
            .overflow_hidden()
            .on_scroll(cx.listener(|v, e: &ScrollEvent, _, cx| {
                if v.menu.is_some() {
                    return;
                }
                let delta = f32::from(e.delta.pixel_delta(px(28.)).y);
                v.browser.update(cx, |b, _| b.scroll_tree(delta));
                cx.notify();
            }))
            .children(drawn);
        if !sticky_elements.is_empty() {
            tree = tree.child(
                div()
                    .id("tree-sticky-scroll")
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .flex()
                    .flex_col()
                    .border_b_1()
                    .border_color(rgb(theme::BORDER_SUBTLE))
                    .children(sticky_elements),
            );
        }
        let tree = tree.into_any_element();
        let divider = div()
            .absolute()
            .left(px(split))
            .top(px(title_bar::HEIGHT))
            .bottom_0()
            .w(px(5.))
            .bg(rgb(theme::BG_TREE_BADGE))
            .bg(rgb(theme::BG_LIST))
            .border_l_1()
            .border_color(rgb(theme::BORDER_SUBTLE))
            .cursor_col_resize()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|v, _, _, cx| {
                    v.sidebar.update(cx, |s, _| s.start_resizing());
                }),
            )
            .into_any_element();
        Some((tree, divider, split + 5.))
    }
}

#[cfg(test)]
mod tests {
    use super::{NavRow, find_active_nav_row, tree_name_command, tree_toggle_command, visible_nav};
    use pixhive_application::viewing::{NavGroup, ViewerCommand};
    use std::path::PathBuf;
    #[test]
    fn visible_nav_keeps_partial_rows_and_clamps_offset() {
        let heights = [36., 28., 28., 28., 18.];
        let mut y = 40.;
        assert_eq!(visible_nav(&heights, 56., &mut y), 1..4);
        y = 999.;
        assert_eq!(visible_nav(&heights, 56., &mut y), 2..5);
        assert_eq!(y, 82.);
    }
    #[test]
    fn tree_name_click_selects_without_toggling() {
        let path = std::path::PathBuf::from("root/a");
        assert_eq!(
            tree_name_command(path.clone()),
            ViewerCommand::OpenFolder(path.clone())
        );
        assert_eq!(
            tree_toggle_command(NavGroup::Opened, path.clone()),
            ViewerCommand::ToggleBranch {
                group: NavGroup::Opened,
                path
            }
        );
    }
    #[test]
    fn reveal_nav_offset_scrolls_minimally() {
        assert_eq!(super::reveal_nav_offset(40., 60., 28., 100.), 40.);
        assert_eq!(super::reveal_nav_offset(40., 12., 28., 100.), 12.);
        assert_eq!(super::reveal_nav_offset(40., 120., 28., 100.), 48.);
    }
    #[test]
    fn find_active_nav_row_returns_matching_position_and_height() {
        let root = PathBuf::from("root");
        let child = PathBuf::from("root/a");
        let rows = vec![
            NavRow::Heading(NavGroup::Favorites),
            NavRow::Root {
                group: NavGroup::Favorites,
                index: 0,
                path: root.clone(),
            },
            NavRow::Break,
            NavRow::Heading(NavGroup::Opened),
            NavRow::Root {
                group: NavGroup::Opened,
                index: 0,
                path: root.clone(),
            },
            NavRow::Folder {
                group: NavGroup::Opened,
                origin: root.clone(),
                path: child.clone(),
                depth: 1,
            },
        ];
        assert_eq!(
            find_active_nav_row(&rows, NavGroup::Favorites, &root, &root),
            Some((36., 28.))
        );
        assert_eq!(
            find_active_nav_row(&rows, NavGroup::Opened, &root, &child),
            Some((146., 28.))
        );
        assert_eq!(
            find_active_nav_row(&rows, NavGroup::Favorites, &root, &child),
            None
        );
    }
    #[test]
    fn sticky_nav_indices_tracks_ancestors_and_caps_at_max() {
        let root = PathBuf::from("root");
        let rows = vec![
            NavRow::Heading(NavGroup::Opened), // 0: y=0..36
            NavRow::Root {
                group: NavGroup::Opened,
                index: 0,
                path: root.clone(),
            }, // 1: y=36..64
            NavRow::Folder {
                group: NavGroup::Opened,
                origin: root.clone(),
                path: root.join("d1"),
                depth: 1,
            }, // 2: y=64..92
            NavRow::Folder {
                group: NavGroup::Opened,
                origin: root.clone(),
                path: root.join("d1/d2"),
                depth: 2,
            }, // 3: y=92..120
            NavRow::Folder {
                group: NavGroup::Opened,
                origin: root.clone(),
                path: root.join("d1/d2/d3"),
                depth: 3,
            }, // 4: y=120..148
            NavRow::Folder {
                group: NavGroup::Opened,
                origin: root.clone(),
                path: root.join("d1/d2/d3/d4"),
                depth: 4,
            }, // 5: y=148..176
            NavRow::Folder {
                group: NavGroup::Opened,
                origin: root.clone(),
                path: root.join("d1/d2/d3/d4/d5"),
                depth: 5,
            }, // 6: y=176..204
        ];
        let heights: Vec<_> = rows.iter().map(NavRow::height).collect();
        assert!(super::sticky_nav_indices(&rows, &heights, 0., 5).is_empty());
        assert_eq!(super::sticky_nav_indices(&rows, &heights, 40., 5), vec![0]);
        assert_eq!(
            super::sticky_nav_indices(&rows, &heights, 100., 5),
            vec![0, 1, 2]
        );
        // Deepest 5 ancestors kept when exceeding max_rows
        assert_eq!(
            super::sticky_nav_indices(&rows, &heights, 180., 5),
            vec![1, 2, 3, 4, 5]
        );
    }
}
