mod chrome;
mod model;

use super::*;
use chrome::{nav_action_bar, nav_rail};
pub(super) use model::should_toggle_on_tree_click;
use model::{
    NAV_ACTION_BAR, NAV_RAIL_WIDTH, NAV_ROW, NAV_STICKY_ELLIPSIS, NAV_STICKY_MAX, NavRow,
    StickyNavItem, estimate_nav_row_width, find_active_nav_index, nav_rows, reveal_nav_offset,
    sticky_nav_items, tree_name_command, tree_toggle_command, visible_uniform_nav,
};
use std::path::{Path, PathBuf};

fn build_sticky_overlay(sticky_elements: Vec<AnyElement>) -> Stateful<Div> {
    div()
        .id("tree-sticky-scroll")
        .absolute()
        .top_0()
        .left_0()
        .right_0()
        .flex()
        .flex_col()
        .bg(rgb(theme::bg_nav_opened()))
        .border_b_1()
        .border_color(rgb(theme::border_subtle()))
        .occlude()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
        .on_mouse_down(MouseButton::Middle, |_, _, cx| cx.stop_propagation())
        .children(sticky_elements)
}

impl Viewer {
    fn tree_row_toggle(
        &self,
        origin: &Path,
        path: &Path,
        sticky: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let vm = self.service.view_model();
        let pending = vm.tree_pending(path);
        let known_empty = vm.tree_known(path) && vm.tree_folders(path).is_empty();
        let open = vm.is_expanded(origin, path);
        let toggle = path.to_path_buf();
        let toggle_view = cx.entity().downgrade();
        let id = (
            "toggle",
            nav_item::nav_id(
                if sticky { "sticky-toggle" } else { "toggle" },
                origin,
                path,
            ),
        );
        ui::nav_toggle_button(id, pending, known_empty, open, move |_, cx| {
            let _ = toggle_view.update(cx, |v, cx| {
                cx.stop_propagation();
                v.command(tree_toggle_command(toggle.clone()), cx);
            });
        })
    }
    fn on_tree_folder_click(&mut self, origin: &Path, path: &Path, cx: &mut Context<Self>) {
        if self.service.view_model().is_picking() {
            return;
        }
        let toggle = {
            let selected =
                nav_item::is_nav_selected(self.active_nav_target().as_ref(), origin, path);
            let vm = self.service.view_model();
            let expanded = vm.is_expanded(origin, path);
            let known = vm.tree_known(path);
            let empty = known && vm.tree_folders(path).is_empty();
            should_toggle_on_tree_click(selected, expanded, known, empty)
        };
        self.command(tree_name_command(path.to_path_buf()), cx);
        if toggle {
            self.command(tree_toggle_command(path.to_path_buf()), cx);
        }
    }
    fn tree_row(
        &self,
        origin: PathBuf,
        path: PathBuf,
        depth: usize,
        sticky: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let active_target = self.active_nav_target();
        let active = nav_item::is_nav_selected(active_target.as_ref(), &origin, &path);
        let name = ui::file_name_label(&path);
        let (display_name, tooltip_name) = match nav_item::split_bracket_prefix(&name) {
            Some((_, body)) => (body.to_owned(), Some(name)),
            None => (name, None),
        };
        let select = path.clone();
        let row_kind = if sticky {
            "sticky-tree-row"
        } else {
            "tree-row"
        };
        let row_id = nav_item::nav_id(row_kind, &origin, &path);
        let mut row = ui::nav_pill(("tree-row", row_id), active)
            .pl(px(depth as f32 * 14.))
            .pr_2()
            .when_some(tooltip_name, |row, full| {
                row.tooltip(move |_, cx| ui::tip_view(full.clone(), cx))
            })
            .text_color(rgb(if active {
                theme::text_primary()
            } else {
                theme::text_nav_child()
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
        row = row.child(self.tree_row_toggle(&origin, &path, sticky, cx));
        let toggle_origin = origin.clone();
        row = row.child(
            div()
                .id(("folder", row_id))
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
                .child(icons::folder_icon(false, active).mr_2())
                .flex()
                .items_center()
                .h_full()
                .min_w_0()
                .child(div().min_w_0().truncate().child(display_name))
                .on_click(cx.listener(move |v, _, _, cx| {
                    v.on_tree_folder_click(&toggle_origin, &select, cx);
                })),
        );
        ui::nav_pill_frame(NAV_ROW)
            .child(
                div()
                    .absolute()
                    .left(px(layout::ROOT_LINE_LEFT))
                    .top_0()
                    .bottom_0()
                    .w(px(1.))
                    .bg(rgb(theme::rule())),
            )
            .child(row)
            .into_any_element()
    }
    fn render_nav_row(&self, row: NavRow, sticky: bool, cx: &mut Context<Self>) -> AnyElement {
        match row {
            NavRow::Root { index, path } => self.library_row(index, path, sticky, cx),
            NavRow::Folder {
                origin,
                path,
                depth,
            } => self.tree_row(origin, path, depth, sticky, cx),
        }
    }
    fn render_sticky_nav(
        &self,
        nav: &[NavRow],
        heights: &[f32],
        tree_offset: f32,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        sticky_nav_items(nav, heights, tree_offset, NAV_STICKY_MAX)
            .into_iter()
            .filter_map(|item| match item {
                StickyNavItem::Row(idx) => {
                    let row = nav.get(idx)?.clone();
                    Some(self.render_nav_row(row, true, cx))
                }
                StickyNavItem::Ellipsis => Some(
                    div()
                        .h(px(NAV_STICKY_ELLIPSIS))
                        .w_full()
                        .px(px(28.))
                        .flex()
                        .items_center()
                        .bg(rgb(theme::bg_nav_opened()))
                        .text_color(rgb(theme::text_subtle()))
                        .child(theme::ELLIPSIS)
                        .into_any_element(),
                ),
            })
            .collect()
    }

    fn sync_tree_scroll(
        &mut self,
        nav: &[NavRow],
        heights: &[f32],
        nav_height: f32,
        cx: &mut Context<Self>,
    ) -> (std::ops::Range<usize>, f32) {
        if self.browser.read(cx).reveal_tree() {
            if let Some((active_origin, active_folder)) = self.active_nav_target()
                && let Some(active_idx) = find_active_nav_index(nav, &active_origin, &active_folder)
            {
                let y = heights.iter().take(active_idx).sum::<f32>();
                let next = reveal_nav_offset(nav, heights, y, NAV_STICKY_MAX);
                self.browser.update(cx, |b, _| b.set_tree_offset(next));
            }
            self.browser.update(cx, |b, _| b.set_reveal_tree(false));
        }
        let range = self.browser.update(cx, |b, _| {
            let mut offset = b.tree_offset();
            let range = visible_uniform_nav(nav.len(), NAV_ROW, nav_height, &mut offset);
            b.set_tree_offset(offset);
            range
        });
        (range, self.browser.read(cx).tree_offset())
    }

    pub(super) fn sidebar_available(&self) -> bool {
        let vm = self.service.view_model();
        vm.roots().next().is_some() || vm.bookmarks().next().is_some()
    }

    pub(super) fn sidebar_shown(&self) -> bool {
        self.service.view_model().sidebar_visible() && self.sidebar_available()
    }

    fn rail_folder_tooltip(&self) -> String {
        let root_name = self
            .active_nav_target()
            .map(|(origin, _)| ui::file_name_label(&origin))
            .or_else(|| {
                self.service
                    .view_model()
                    .roots()
                    .next()
                    .map(|path| ui::file_name_label(path))
            });
        match root_name {
            Some(name) if !name.is_empty() => format!("{name}（{}）", text::SIDEBAR_SHOW),
            _ => text::SIDEBAR_SHOW.into(),
        }
    }

    pub(super) fn sidebar_split(&self, width: f32, cx: &Context<Self>) -> f32 {
        let desired = if self.sidebar_shown() {
            self.sidebar.read(cx).width()
        } else {
            0.
        };
        title_bar::split_width(width, desired)
    }

    fn nav_rail_panel(&self, cx: &mut Context<Self>) -> (AnyElement, AnyElement, f32) {
        let rail = nav_rail(
            self.active_nav_target().is_some(),
            self.service.view_model().is_picking(),
            self.rail_folder_tooltip(),
            cx,
        );
        let divider = div()
            .id("nav-rail-divider")
            .absolute()
            .left(px(NAV_RAIL_WIDTH))
            .top(px(title_bar::HEIGHT))
            .bottom_0()
            .w(px(1.))
            .bg(rgb(theme::border_subtle()))
            .into_any_element();
        (rail, divider, NAV_RAIL_WIDTH + 1.)
    }

    pub(super) fn nav_tree_panel(
        &mut self,
        w: f32,
        h: f32,
        cx: &mut Context<Self>,
    ) -> Option<(AnyElement, AnyElement, f32)> {
        if !self.sidebar_available() {
            return None;
        }
        if !self.service.view_model().sidebar_visible() {
            return Some(self.nav_rail_panel(cx));
        }
        let root_drag = self.sidebar.read(cx).root_drag().filter(|d| d.moving);
        let nav = if root_drag.is_some() {
            self.service
                .view_model()
                .roots()
                .enumerate()
                .map(|(index, path)| NavRow::Root {
                    index,
                    path: path.clone(),
                })
                .collect()
        } else {
            nav_rows(&mut self.service)
        };
        let nav_height = (h - title_bar::HEIGHT - NAV_ACTION_BAR).max(0.);
        let heights: Vec<_> = vec![NAV_ROW; nav.len()];
        let (range, tree_offset) = if root_drag.is_some() {
            let mut offset = 0.;
            let range = visible_uniform_nav(nav.len(), NAV_ROW, nav_height, &mut offset);
            (range, offset)
        } else {
            self.sync_tree_scroll(&nav, &heights, nav_height, cx)
        };
        let sticky_elements = if root_drag.is_some() {
            Vec::new()
        } else {
            self.render_sticky_nav(&nav, &heights, tree_offset, cx)
        };
        let mut top = range.start as f32 * NAV_ROW - tree_offset;
        let mut drawn = Vec::with_capacity(range.len());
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
            .bg(rgb(theme::bg_nav_opened()))
            .text_size(px(theme::TEXT_SIZE_NAV))
            .overflow_hidden()
            .on_scroll(cx.listener(|v, e: &ScrollEvent, _, cx| {
                if v.menu.is_some() {
                    return;
                }
                let delta = f32::from(e.delta.pixel_delta(px(28.)).y);
                if v.browser.update(cx, |b, _| b.scroll_tree(delta)) {
                    cx.notify();
                }
            }))
            .children(drawn);
        if !sticky_elements.is_empty() {
            tree = tree.child(build_sticky_overlay(sticky_elements));
        }
        if let Some(drag) = root_drag
            && let Some(slot) = drag.slot
            && drag.destination().is_some()
        {
            let y = (slot as f32 * NAV_ROW - tree_offset).max(0.);
            tree = tree.child(
                div()
                    .absolute()
                    .left(px(layout::ROOT_INDENT))
                    .right(px(layout::ROOT_INDENT))
                    .top(px(y - 1.))
                    .h(px(2.))
                    .rounded_full()
                    .bg(rgb(theme::sand())),
            );
        }
        let panel = div()
            .id("nav-panel")
            .absolute()
            .top(px(title_bar::HEIGHT))
            .bottom_0()
            .w(px(split))
            .flex()
            .flex_col()
            .bg(rgb(theme::bg_nav_opened()))
            .child(nav_action_bar(
                self.active_nav_target().is_some(),
                self.service.view_model().is_picking(),
                cx,
            ))
            .child(tree)
            .into_any_element();
        let divider = self.nav_resize_divider(split, w, cx);
        Some((panel, divider, split + 5.))
    }

    fn nav_resize_divider(
        &self,
        split: f32,
        window_width: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        div()
            .absolute()
            .left(px(split))
            .top(px(title_bar::HEIGHT))
            .bottom_0()
            .w(px(5.))
            .bg(rgb(theme::bg_list()))
            .border_l_1()
            .border_color(rgb(theme::border_subtle()))
            .cursor_col_resize()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |v, event: &MouseDownEvent, _, cx| {
                    if event.click_count == 2 {
                        cx.stop_propagation();
                        v.auto_fit_sidebar(window_width, cx);
                    } else {
                        v.start_sidebar_resize(cx);
                    }
                }),
            )
            .into_any_element()
    }
    fn auto_fit_sidebar(&mut self, window_width: f32, cx: &mut Context<Self>) {
        if self.service.view_model().is_picking() {
            return;
        }
        let nav = nav_rows(&mut self.service);
        let desired = nav
            .iter()
            .map(|row| match row {
                NavRow::Root { path, .. } => {
                    let label = self.entry_label(path);
                    estimate_nav_row_width(0, &label)
                }
                NavRow::Folder { path, depth, .. } => {
                    let name = ui::file_name_label(path);
                    let display = match nav_item::split_bracket_prefix(&name) {
                        Some((_, body)) => body,
                        None => name.as_str(),
                    };
                    estimate_nav_row_width(*depth, display)
                }
            })
            .fold(0.0_f32, f32::max);
        if self
            .sidebar
            .update(cx, |s, _| s.set_auto_fit_width(desired, window_width))
        {
            cx.notify();
        }
    }
    fn start_sidebar_resize(&mut self, cx: &mut Context<Self>) {
        if !self.service.view_model().is_picking() {
            self.sidebar.update(cx, |s, _| s.start_resizing());
        }
    }
}
