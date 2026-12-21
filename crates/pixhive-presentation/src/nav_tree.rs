// 一覧画面のフォルダツリー（行生成・表示範囲・追従・描画）が同じ NavRow と定数を共有するため1ファイルにまとめている。
use super::*;
use pixhive_application::viewing::NavGroup;
use std::path::{Path, PathBuf};

const NAV_ACTION_BAR: f32 = 28.;
const NAV_HEADING: f32 = 36.;
const NAV_ROW: f32 = 28.;
const NAV_BREAK: f32 = 18.;
const NAV_RULE: f32 = 9.;
const NAV_STICKY_MAX: usize = 7;
const NAV_STICKY_ELLIPSIS: f32 = 20.;

fn sticky_nav_height(
    rows: &[NavRow],
    heights: &[f32],
    offset: f32,
    max_rows: usize,
    active_idx: Option<usize>,
) -> f32 {
    sticky_nav_items(rows, heights, offset, max_rows, active_idx)
        .iter()
        .map(|item| match item {
            StickyNavItem::Row(idx) => heights.get(*idx).copied().unwrap_or(0.),
            StickyNavItem::Ellipsis => NAV_STICKY_ELLIPSIS,
        })
        .sum()
}

fn reveal_nav_offset(
    rows: &[NavRow],
    heights: &[f32],
    active_idx: usize,
    y: f32,
    max_sticky_rows: usize,
) -> f32 {
    if y <= 0. {
        return 0.;
    }
    let ideal_sticky = sticky_nav_height(rows, heights, y, max_sticky_rows, Some(active_idx));
    let mut offset = (y - ideal_sticky).max(0.);
    // Guard against a deeply nested sibling above the active row creating a taller
    // sticky stack that would cover the active row.
    for _ in 0..max_sticky_rows.saturating_add(2) {
        if offset <= 0. {
            return 0.;
        }
        let actual_sticky =
            sticky_nav_height(rows, heights, offset, max_sticky_rows, Some(active_idx));
        if y - offset >= actual_sticky {
            break;
        }
        offset = (y - actual_sticky).max(0.);
    }
    offset
}

fn tree_name_command(path: PathBuf) -> ViewerCommand {
    ViewerCommand::OpenFolder(path)
}
fn tree_toggle_command(group: NavGroup, path: PathBuf) -> ViewerCommand {
    ViewerCommand::ToggleBranch { group, path }
}
pub(super) fn should_expand_on_tree_click(
    expanded: bool,
    tree_known: bool,
    known_empty: bool,
) -> bool {
    !expanded && !(tree_known && known_empty)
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

#[derive(Debug, PartialEq, Eq)]
enum StickyNavItem {
    Row(usize),
    Ellipsis,
}

fn sticky_nav_items(
    rows: &[NavRow],
    heights: &[f32],
    offset: f32,
    max_rows: usize,
    active_idx: Option<usize>,
) -> Vec<StickyNavItem> {
    if offset <= 0. || max_rows == 0 || rows.is_empty() {
        return Vec::new();
    }
    let mut y = 0.;
    let mut ancestors: Vec<(usize, usize)> = Vec::new();
    let mut result: Option<Vec<usize>> = None;
    let mut active_passed = false;
    for (i, (row, height)) in rows.iter().zip(heights.iter()).enumerate() {
        if y + height > offset {
            let Some(level) = row.sticky_level() else {
                return Vec::new();
            };
            while ancestors.last().is_some_and(|(l, _)| *l >= level) {
                ancestors.pop();
            }
            let mut pinned: Vec<usize> = ancestors.iter().map(|(_, idx)| *idx).collect();
            if active_passed
                && let Some(act) = active_idx
                && pinned.last() != Some(&act)
                && !pinned.is_empty()
            {
                pinned.push(act);
            }
            result = Some(pinned);
            break;
        }
        if active_idx == Some(i) {
            active_passed = true;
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
                    active_passed = false;
                } else {
                    while ancestors.last().is_some_and(|(l, _)| *l >= 1) {
                        ancestors.pop();
                    }
                    active_passed = false;
                }
            }
        }
        y += height;
    }
    let Some(pinned) = result else {
        return Vec::new();
    };
    if pinned.len() <= max_rows {
        return pinned.into_iter().map(StickyNavItem::Row).collect();
    }
    if max_rows <= 3 {
        let start = pinned.len().saturating_sub(max_rows);
        return pinned[start..]
            .iter()
            .copied()
            .map(StickyNavItem::Row)
            .collect();
    }
    let tail_len = max_rows - 3;
    let tail_start = pinned.len() - tail_len;
    let mut items = Vec::with_capacity(max_rows);
    items.push(StickyNavItem::Row(pinned[0]));
    items.push(StickyNavItem::Row(pinned[1]));
    items.push(StickyNavItem::Ellipsis);
    items.extend(pinned[tail_start..].iter().copied().map(StickyNavItem::Row));
    items
}

fn find_active_nav_index(
    rows: &[NavRow],
    active_group: NavGroup,
    active_origin: &Path,
    active_folder: &Path,
) -> Option<usize> {
    rows.iter().position(|row| match row {
        NavRow::Root { group, path, .. } => {
            *group == active_group && path == active_origin && path == active_folder
        }
        NavRow::Folder {
            group,
            origin,
            path,
            ..
        } => *group == active_group && origin == active_origin && path == active_folder,
        _ => false,
    })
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
    fn on_tree_folder_click(
        &mut self,
        group: NavGroup,
        origin: &Path,
        path: &Path,
        cx: &mut Context<Self>,
    ) {
        if self.service.view_model().is_picking() {
            return;
        }
        let expand = {
            let vm = self.service.view_model();
            let expanded = vm.is_expanded(group, origin, path);
            let known = vm.tree_known(path);
            let empty = known && vm.tree_folders(&path.to_path_buf()).is_empty();
            should_expand_on_tree_click(expanded, known, empty)
        };
        self.command(tree_name_command(path.to_path_buf()), cx);
        if expand {
            self.command(tree_toggle_command(group, path.to_path_buf()), cx);
        }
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
        let toggle_origin = origin.clone();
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
                    v.on_tree_folder_click(group, &toggle_origin, &select, cx);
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
    fn nav_action_bar(&self, cx: &mut Context<Self>) -> AnyElement {
        let can_reveal = self.active_nav_target().is_some();
        let mut reveal_btn = div()
            .id("nav-reveal-current")
            .w(px(24.))
            .h(px(20.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(4.))
            .text_color(rgb(if can_reveal {
                theme::TEXT_NAV_ROOT
            } else {
                theme::TEXT_SUBTLE
            }))
            .child(sidebar::glyph("\u{e81d}", 13.));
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
            .rounded(px(4.))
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
            .px_2()
            .flex()
            .items_center()
            .justify_between()
            .bg(rgb(theme::BG_SIDEBAR))
            .border_b_1()
            .border_color(rgb(theme::BORDER_SUBTLE))
            .text_size(px(11.5))
            .text_color(rgb(theme::TEXT_SUBTLE))
            .child("ナビ")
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
    fn render_sticky_nav(
        &self,
        nav: &[NavRow],
        heights: &[f32],
        tree_offset: f32,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let active_idx =
            self.active_nav_target()
                .and_then(|(active_group, active_origin, active_folder)| {
                    find_active_nav_index(nav, active_group, &active_origin, &active_folder)
                });
        sticky_nav_items(nav, heights, tree_offset, NAV_STICKY_MAX, active_idx)
            .into_iter()
            .filter_map(|item| match item {
                StickyNavItem::Row(idx) => {
                    let row = nav.get(idx)?.clone();
                    if matches!(row, NavRow::Break | NavRow::Rule) {
                        return None;
                    }
                    Some(self.render_nav_row(row, true, cx))
                }
                StickyNavItem::Ellipsis => Some(
                    div()
                        .h(px(NAV_STICKY_ELLIPSIS))
                        .w_full()
                        .px(px(28.))
                        .flex()
                        .items_center()
                        .bg(rgb(theme::BG_NAV_OPENED))
                        .text_color(rgb(theme::TEXT_SUBTLE))
                        .child("...")
                        .into_any_element(),
                ),
            })
            .collect()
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
        let nav_height = (h - title_bar::HEIGHT - NAV_ACTION_BAR).max(0.);
        let heights: Vec<_> = nav.iter().map(NavRow::height).collect();
        if self.browser.read(cx).reveal_tree() {
            if let Some((active_group, active_origin, active_folder)) = self.active_nav_target()
                && let Some(active_idx) =
                    find_active_nav_index(&nav, active_group, &active_origin, &active_folder)
            {
                let y = heights.iter().take(active_idx).sum::<f32>();
                let next = reveal_nav_offset(&nav, &heights, active_idx, y, NAV_STICKY_MAX);
                self.browser.update(cx, |b, _| {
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
        let sticky_elements = self.render_sticky_nav(&nav, &heights, tree_offset, cx);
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
            .flex_1()
            .relative()
            .w_full()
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
        let tree = div()
            .id("nav-panel")
            .absolute()
            .top(px(title_bar::HEIGHT))
            .bottom_0()
            .w(px(split))
            .flex()
            .flex_col()
            .bg(rgb(theme::BG_NAV_OPENED))
            .child(self.nav_action_bar(cx))
            .child(tree)
            .into_any_element();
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
    use super::{
        NavRow, find_active_nav_index, tree_name_command, tree_toggle_command, visible_nav,
    };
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
    fn should_expand_on_tree_click_only_when_closed_and_not_known_empty() {
        assert!(super::should_expand_on_tree_click(false, false, false));
        assert!(super::should_expand_on_tree_click(false, true, false));
        assert!(!super::should_expand_on_tree_click(false, true, true));
        assert!(!super::should_expand_on_tree_click(true, false, false));
        assert!(!super::should_expand_on_tree_click(true, true, false));
    }
    #[test]
    fn reveal_nav_offset_pins_active_below_sticky_header() {
        let root = PathBuf::from("root");
        let mut rows = vec![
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
        ];
        // Siblings pushing active row far down
        for i in 0..10 {
            rows.push(NavRow::Folder {
                group: NavGroup::Opened,
                origin: root.clone(),
                path: root.join(format!("d1/sib{i}")),
                depth: 2,
            });
        }
        let active_idx = rows.len();
        rows.push(NavRow::Folder {
            group: NavGroup::Opened,
            origin: root.clone(),
            path: root.join("d1/target"),
            depth: 2,
        });
        let heights: Vec<_> = rows.iter().map(NavRow::height).collect();
        let y: f32 = heights.iter().take(active_idx).sum();
        // Ancestors [0 (36), 1 (28), 2 (28)] total 92px; target sits right below them
        let offset = super::reveal_nav_offset(&rows, &heights, active_idx, y, 7);
        assert_eq!(offset, y - 92.);
        let sticky_h = super::sticky_nav_height(&rows, &heights, offset, 7, Some(active_idx));
        assert_eq!(sticky_h, 92.);
        assert_eq!(y - offset, sticky_h);

        // Near top of tree, clamps cleanly to 0
        assert_eq!(super::reveal_nav_offset(&rows, &heights, 2, 64., 7), 0.);
    }
    #[test]
    fn find_active_nav_index_returns_matching_row() {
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
            find_active_nav_index(&rows, NavGroup::Favorites, &root, &root),
            Some(1)
        );
        assert_eq!(
            find_active_nav_index(&rows, NavGroup::Opened, &root, &child),
            Some(5)
        );
        assert_eq!(
            find_active_nav_index(&rows, NavGroup::Favorites, &root, &child),
            None
        );
    }
    #[test]
    fn sticky_nav_items_tracks_ancestors_active_and_truncates_with_ellipsis() {
        use super::StickyNavItem::{Ellipsis, Row};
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
            NavRow::Folder {
                group: NavGroup::Opened,
                origin: root.clone(),
                path: root.join("d1/d2/d3/d4/d5/d6"),
                depth: 6,
            }, // 7: y=204..232
            NavRow::Folder {
                group: NavGroup::Opened,
                origin: root.clone(),
                path: root.join("d1/d2/d3/d4/d5/d6_sib"),
                depth: 6,
            }, // 8: y=232..260
        ];
        let heights: Vec<_> = rows.iter().map(NavRow::height).collect();
        assert!(super::sticky_nav_items(&rows, &heights, 0., 7, None).is_empty());
        assert_eq!(
            super::sticky_nav_items(&rows, &heights, 40., 7, None),
            vec![Row(0)]
        );
        assert_eq!(
            super::sticky_nav_items(&rows, &heights, 100., 7, None),
            vec![Row(0), Row(1), Row(2)]
        );
        // Active folder scrolled past above its sibling stays pinned
        assert_eq!(
            super::sticky_nav_items(&rows, &heights, 240., 7, Some(7)),
            vec![Row(0), Row(1), Ellipsis, Row(4), Row(5), Row(6), Row(7)]
        );
    }
}
