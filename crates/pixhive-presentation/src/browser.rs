use super::*;
use pixhive_application::viewing::NavGroup;
use std::path::PathBuf;

fn reveal_nav_offset(offset: f32, y: f32, row_height: f32, nav_height: f32) -> f32 {
    if y < offset {
        y
    } else if y + row_height > offset + nav_height {
        y + row_height - nav_height
    } else {
        offset
    }
}

const NAV_HEADING: f32 = 36.;
const NAV_ROW: f32 = 28.;
const NAV_BREAK: f32 = 18.;
const NAV_RULE: f32 = 9.;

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
        .child(div().h(px(2.)).w_full().bg(rgb(0x8a7d72)))
}
pub(super) struct Browser {
    pub columns: usize,
    pub reveal: bool,
    tree_offset: f32,
    reveal_tree: bool,
    pub(super) offset: f32,
    pub(super) list_width: f32,
    pub(super) thumbnail_wheel: f32,
    generation: Option<u64>,
}
impl Default for Browser {
    fn default() -> Self {
        Self {
            columns: 1,
            reveal: false,
            tree_offset: 0.,
            reveal_tree: false,
            offset: 0.,
            list_width: 0.,
            thumbnail_wheel: 0.,
            generation: None,
        }
    }
}
impl EventEmitter<ViewerCommand> for Browser {}
fn visible(
    count: usize,
    columns: usize,
    height: f32,
    pitch: f32,
    offset: &mut f32,
) -> std::ops::Range<usize> {
    let pitch = pitch.max(1.);
    *offset = offset.clamp(
        0.,
        (count.div_ceil(columns) as f32 * pitch - height).max(0.),
    );
    ((*offset / pitch).floor() as usize * columns).min(count)
        ..(((height + *offset) / pitch).ceil() as usize * columns).min(count)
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
    fn tree_row(
        &self,
        group: NavGroup,
        origin: PathBuf,
        path: PathBuf,
        depth: usize,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let open = self.service.view_model().is_expanded(group, &origin, &path);
        let active_target = self.active_nav_target();
        let active = sidebar::is_nav_selected(active_target.as_ref(), group, &origin, &path);
        let pending = self.service.view_model().tree_pending(&path);
        let known_empty = self.service.view_model().tree_known(&path)
            && self.service.view_model().tree_folders(&path).is_empty();
        let name = path
            .file_name()
            .unwrap_or(path.as_os_str())
            .to_string_lossy()
            .into_owned();
        let toggle = path.clone();
        let select = path.clone();
        let mut row = div()
            .id((
                "tree-row",
                sidebar::nav_id("tree-row", group, &origin, &path),
            ))
            .flex()
            .relative()
            .flex_none()
            .h(px(28.))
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
        row = row.child(
            div()
                .absolute()
                .left(px(sidebar::ROOT_LINE_LEFT))
                .top_0()
                .bottom_0()
                .w(px(1.))
                .bg(rgb(sidebar::rule_color(group))),
        );
        if depth >= 1 {
            row = row.child(
                div()
                    .absolute()
                    .left(px(sidebar::ROOT_INDENT + 7.))
                    .top_0()
                    .bottom_0()
                    .w(px(1.))
                    .bg(rgb(sidebar::rule_color(group))),
            );
        }
        if pending {
            row = row.child(div().w(px(23.)).flex().justify_center().child("…"));
        } else if known_empty {
            row = row.child(div().w(px(23.)));
        } else {
            row = row.child(
                div()
                    .id(("toggle", sidebar::nav_id("toggle", group, &origin, &path)))
                    .w(px(23.))
                    .h_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(4.))
                    .text_color(rgb(0x999999))
                    .hover(|s| s.bg(rgb(0x3a3a3d)).text_color(rgb(theme::TEXT_PRIMARY)))
                    .cursor_pointer()
                    .child(if open { "▾" } else { "▸" })
                    .on_click(cx.listener(move |v, _, _, cx| {
                        cx.stop_propagation();
                        v.command(tree_toggle_command(group, toggle.clone()), cx);
                    })),
            );
        }
        row.child(
            div()
                .id(("folder", sidebar::nav_id("folder", group, &origin, &path)))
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
                .child(div().min_w_0().truncate().child(name))
                .on_click(cx.listener(move |v, _, _, cx| {
                    if !v.service.view_model().is_picking() {
                        v.command(tree_name_command(select.clone()), cx);
                    }
                })),
        )
        .into_any_element()
    }
    pub(super) fn browse(
        &mut self,
        w: f32,
        h: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut pane = div().size_full().text_sm();
        if !self.service.view_model().state().viewing {
            pane = pane.bg(rgb(0x101010));
        }
        let generation = self.service.view_model().generation();
        let (restore_offset, restore_reveal) = self.service.view_model().restore_position();
        self.browser.update(cx, |b, _| {
            if b.generation != Some(generation) {
                b.generation = Some(generation);
                (b.offset, b.reveal) = (restore_offset, restore_reveal);
                b.reveal_tree = true;
            }
        });
        let mut split = 0.;
        let nav = self.nav_rows();
        if !nav.is_empty() {
            let nav_height = (h - title_bar::HEIGHT).max(0.);
            let heights: Vec<_> = nav.iter().map(NavRow::height).collect();
            if self.browser.read(cx).reveal_tree {
                if let Some((active_group, active_origin, active_folder)) = self.active_nav_target()
                {
                    let mut y = 0.;
                    for row in &nav {
                        let hit = match row {
                            NavRow::Root { group, path, .. } => {
                                *group == active_group
                                    && *path == active_origin
                                    && *path == active_folder
                            }
                            NavRow::Folder {
                                group,
                                origin,
                                path,
                                ..
                            } => {
                                *group == active_group
                                    && *origin == active_origin
                                    && *path == active_folder
                            }
                            _ => false,
                        };
                        if hit {
                            self.browser.update(cx, |b, _| {
                                b.tree_offset =
                                    reveal_nav_offset(b.tree_offset, y, row.height(), nav_height);
                            });
                            break;
                        }
                        y += row.height();
                    }
                }
                self.browser.update(cx, |b, _| b.reveal_tree = false);
            }
            let range = self.browser.update(cx, |b, _| {
                visible_nav(&heights, nav_height, &mut b.tree_offset)
            });
            let tree_offset = self.browser.read(cx).tree_offset;
            let mut top = heights.iter().take(range.start).sum::<f32>() - tree_offset;
            let mut drawn = Vec::new();
            for row in nav.into_iter().skip(range.start).take(range.len()) {
                let height = row.height();
                let element = match row {
                    NavRow::Heading(group) => self.group_heading(group, cx),
                    NavRow::Root {
                        group: NavGroup::Favorites,
                        index,
                        path,
                    } => self.favorite_row(index, path, cx),
                    NavRow::Root { index, path, .. } => self.opened_row(index, path, cx),
                    NavRow::Folder {
                        group,
                        origin,
                        path,
                        depth,
                    } => self.tree_row(group, origin, path, depth, cx),
                    NavRow::Break => section_break().into_any_element(),
                    NavRow::Rule => sidebar_rule().into_any_element(),
                };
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
            split = title_bar::split_width(w, self.sidebar.read(cx).width);
            pane = pane
                .child(
                    div()
                        .id("tree")
                        .absolute()
                        .top(px(title_bar::HEIGHT))
                        .bottom_0()
                        .w(px(split))
                        .bg(rgb(0x171717))
                        .text_size(px(13.))
                        .overflow_hidden()
                        .on_scroll(cx.listener(|v, e: &ScrollEvent, _, cx| {
                            if v.menu.is_some() {
                                return;
                            }
                            let delta = f32::from(e.delta.pixel_delta(px(28.)).y);
                            v.browser.update(cx, |b, _| b.tree_offset -= delta);
                            cx.notify();
                        }))
                        .children(drawn),
                )
                .child(
                    div()
                        .absolute()
                        .left(px(split))
                        .top(px(title_bar::HEIGHT))
                        .bottom_0()
                        .w(px(5.))
                        .bg(rgb(0x353639))
                        .bg(rgb(0x101010))
                        .border_l_1()
                        .border_color(rgb(0x303030))
                        .cursor_col_resize()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|v, _, _, cx| {
                                v.sidebar.update(cx, |s, _| s.resizing = true);
                            }),
                        ),
                );
            split += 5.;
        }
        if self.service.view_model().state().viewing {
            return pane;
        }
        let height = (h - title_bar::HEIGHT).max(0.);
        let width = (w - split).max(1.);
        if self.service.view_model().is_home() {
            return pane.child(
                div()
                    .absolute()
                    .left(px(split))
                    .top(px(title_bar::HEIGHT))
                    .right_0()
                    .bottom_0()
                    .overflow_hidden()
                    .child(self.render_home(width, height, window, cx)),
            );
        }
        let edge = self.service.view_model().thumbnail_edge();
        let pitch = pixhive_application::settings::thumbnail_pitch(edge);
        let drawn = (width - 12.).clamp(1., edge as f32);
        let request_edge = layout::thumbnail_request(edge as f32, window.scale_factor());
        let columns = ((width / pitch).floor() as usize).max(1);
        let contents = self.service.view_model().current_contents();
        let count = contents.as_ref().map_or(0, |c| c.item_count());
        let selected = self.service.view_model().list_selection();
        let range = self.browser.update(cx, |b, _| {
            b.list_width = width;
            b.columns = columns;
            if b.reveal {
                b.reveal = false;
                let y = (selected.unwrap_or(0) / columns) as f32 * pitch;
                b.offset = b.offset.min(y).max(y + pitch - height);
            }
            visible(count, columns, height, pitch, &mut b.offset)
        });
        let mut grid = div()
            .absolute()
            .left(px(split))
            .top(px(title_bar::HEIGHT))
            .right_0()
            .bottom_0()
            .overflow_hidden()
            .on_scroll(cx.listener(|v, e: &ScrollEvent, _, cx| {
                if v.menu.is_some() {
                    return;
                }
                if !v.service.view_model().is_picking()
                    && let Some(steps) = v.thumbnail_wheel_steps(e, cx)
                {
                    if steps != 0 {
                        v.step_thumbnails(steps, cx);
                    }
                    cx.stop_propagation();
                    cx.notify();
                    return;
                }
                let delta = f32::from(e.delta.pixel_delta(px(44.)).y);
                v.browser.update(cx, |b, _| b.offset -= delta);
                cx.notify();
            }));
        let gutter = ((width - columns as f32 * pitch) / 2.).max(0.);
        let inset = pixhive_application::settings::THUMBNAIL_GAP as f32 / 2.;
        let mut image_wanted = Vec::new();
        let mut cover_wanted = Vec::new();
        if let Some(c) = contents {
            if count == 0 {
                let message = if let Some(error) = c.error.clone() {
                    div()
                        .text_size(px(14.))
                        .text_color(rgb(0xd8d2cc))
                        .child(error)
                } else if self.service.view_model().favorites_list() {
                    div()
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(px(6.))
                        .child(
                            div()
                                .text_size(px(14.))
                                .text_color(rgb(0xd8d2cc))
                                .child("お気に入りはありません"),
                        )
                        .child(
                            div()
                                .text_size(px(12.))
                                .text_color(rgb(theme::TEXT_MUTED))
                                .child("左上の ☆ またはフォルダの右クリックで追加"),
                        )
                } else if self.service.view_model().opened_list() {
                    div()
                        .text_size(px(14.))
                        .text_color(rgb(0xd8d2cc))
                        .child("フォルダはありません")
                } else {
                    div()
                        .text_size(px(14.))
                        .text_color(rgb(0xd8d2cc))
                        .child("空のフォルダ")
                };
                grid = grid.child(
                    div()
                        .size_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(message),
                );
            }
            for i in range {
                let mut tile = div()
                    .id(("thumbnail", i))
                    .on_mouse_down(
                        MouseButton::Middle,
                        cx.listener(move |v, _, _, cx| {
                            cx.stop_propagation();
                            v.command(ViewerCommand::BackgroundItem(i), cx);
                        }),
                    )
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |v, event: &MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            v.open_list_menu(i, event.position, cx);
                        }),
                    )
                    .absolute()
                    .left(px(gutter + (i % columns) as f32 * pitch + inset))
                    .top(px(
                        (i / columns) as f32 * pitch + inset - self.browser.read(cx).offset
                    ))
                    .size(px(drawn))
                    .border_1()
                    .rounded_sm()
                    .bg(rgb(0x171717))
                    .border_color(rgb(if selected == Some(i) {
                        0xc9b8a8
                    } else {
                        0x242424
                    }))
                    .hover(|d| d.border_color(rgb(0x949494)))
                    .cursor_pointer()
                    .on_click(cx.listener(move |v, e: &ClickEvent, _, cx| {
                        cx.stop_propagation();
                        // A second click can land on a new tile after a folder change.
                        if e.click_count() == 1 {
                            v.command(ViewerCommand::OpenItem(i), cx);
                        }
                    }));
                if let Some(folder) = c.folders.get(i).cloned() {
                    let label = folder
                        .file_name()
                        .unwrap_or(folder.as_os_str())
                        .to_string_lossy()
                        .into_owned();
                    let cover = self.service.view_model().cover_image(&folder).map(|path| {
                        self.image_cache.read(cx).resolve(&self.service.request(
                            path,
                            request_edge,
                            request_edge,
                        ))
                    });
                    if cover.is_none() {
                        self.service.request_cover(folder);
                    }
                    let mut body = tile
                        .flex()
                        .flex_col()
                        .overflow_hidden()
                        .child(div().w_full().flex_1().relative());
                    if let Some(request) = &cover
                        && let Some(image) = self.image_cache.read(cx).get(request)
                    {
                        let cover_edge = (drawn - 40.).max(1.);
                        let rect = layout::rects(
                            cover_edge,
                            cover_edge,
                            &[self.image_cache.read(cx).ratio(request).unwrap_or(1.)],
                        )[0];
                        body = div()
                            .id(("thumbnail", i))
                            .on_mouse_down(
                                MouseButton::Middle,
                                cx.listener(move |v, _, _, cx| {
                                    cx.stop_propagation();
                                    v.command(ViewerCommand::BackgroundItem(i), cx);
                                }),
                            )
                            .on_mouse_down(
                                MouseButton::Right,
                                cx.listener(move |v, event: &MouseDownEvent, _, cx| {
                                    cx.stop_propagation();
                                    v.open_list_menu(i, event.position, cx);
                                }),
                            )
                            .absolute()
                            .left(px(gutter + (i % columns) as f32 * pitch + inset))
                            .top(px(
                                (i / columns) as f32 * pitch + inset - self.browser.read(cx).offset
                            ))
                            .size(px(drawn))
                            .border_1()
                            .rounded_sm()
                            .bg(rgb(0x171717))
                            .border_color(rgb(if selected == Some(i) {
                                0xc9b8a8
                            } else {
                                0x242424
                            }))
                            .hover(|d| d.border_color(rgb(0x949494)))
                            .cursor_pointer()
                            .on_click(cx.listener(move |v, e: &ClickEvent, _, cx| {
                                cx.stop_propagation();
                                if e.click_count() == 1 {
                                    v.command(ViewerCommand::OpenItem(i), cx);
                                }
                            }))
                            .flex()
                            .flex_col()
                            .overflow_hidden()
                            .child(
                                div().relative().flex_1().w_full().child(
                                    img(image)
                                        .absolute()
                                        .left(px(rect[0]))
                                        .top(px(rect[1]))
                                        .w(px(rect[2]))
                                        .h(px(rect[3]))
                                        .object_fit(ObjectFit::Contain),
                                ),
                            );
                    } else {
                        body = body.child(
                            div()
                                .flex_1()
                                .w_full()
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(sidebar::folder_icon(true, false)),
                        );
                    }
                    if let Some(request) =
                        cover.filter(|request| !self.image_cache.read(cx).failed(request))
                    {
                        cover_wanted.push(request);
                    }
                    grid = grid.child(
                        body.child(
                            div()
                                .h(px(28.))
                                .w_full()
                                .flex()
                                .items_center()
                                .gap_1()
                                .px_1()
                                .child(sidebar::folder_icon(false, false))
                                .child(div().flex_1().truncate().child(label)),
                        ),
                    );
                    continue;
                }
                if let Some(index) = c.document_index(i) {
                    let label = c.documents[index]
                        .file_name()
                        .unwrap_or(c.documents[index].as_os_str())
                        .to_string_lossy()
                        .into_owned();
                    grid = grid.child(
                        tile.flex()
                            .flex_col()
                            .items_center()
                            .justify_center()
                            .overflow_hidden()
                            .gap_3()
                            .px_2()
                            .child(sidebar::document_icon())
                            .child(div().w_full().text_center().truncate().child(label)),
                    );
                    continue;
                }
                if let Some(index) = c.media_index(i) {
                    let label = c.media[index]
                        .file_name()
                        .unwrap_or(c.media[index].as_os_str())
                        .to_string_lossy()
                        .into_owned();
                    grid = grid.child(
                        tile.flex()
                            .flex_col()
                            .items_center()
                            .justify_center()
                            .overflow_hidden()
                            .gap_3()
                            .px_2()
                            .child(sidebar::media_icon())
                            .child(div().w_full().text_center().truncate().child(label)),
                    );
                    continue;
                }
                let Some(index) = c.image_index(i) else {
                    continue;
                };
                let r = self.image_cache.read(cx).resolve(&self.service.request(
                    c.images[index].path.clone(),
                    request_edge,
                    request_edge,
                ));
                if let Some(image) = self.image_cache.read(cx).get(&r) {
                    let image_edge = (drawn - 2.).max(1.);
                    let rect = layout::rects(
                        image_edge,
                        image_edge,
                        &[self.image_cache.read(cx).ratio(&r).unwrap_or(1.)],
                    )[0];
                    tile = tile.overflow_hidden().child(
                        img(image)
                            .absolute()
                            .left(px(rect[0]))
                            .top(px(rect[1]))
                            .w(px(rect[2]))
                            .h(px(rect[3]))
                            .object_fit(ObjectFit::Contain),
                    );
                } else if self.image_cache.read(cx).failed(&r) {
                    tile = tile.child("×");
                }
                grid = grid.child(tile);
                image_wanted.push(r);
            }
        }
        let (keep, missing) = self.image_cache.update(cx, |cache, _| {
            cache.prepare(&image_wanted, &cover_wanted, |image| {
                let _ = window.drop_image(image);
            })
        });
        self.service.request_images(&keep, &image_wanted, missing);
        if let Some(e) = self.service.view_model().error()
            && self.service.view_model().tab_count() > 0
        {
            grid = grid.child(
                div()
                    .absolute()
                    .bottom_0()
                    .bg(rgb(0x422020))
                    .child(e.to_owned()),
            );
        }
        pane = pane.child(grid);
        self.service.remember_offset(self.browser.read(cx).offset);
        pane
    }
    fn open_list_menu(&mut self, index: usize, position: Point<Pixels>, cx: &mut Context<Self>) {
        if self.service.view_model().is_picking() {
            return;
        }
        let Some(contents) = self.service.view_model().current_contents() else {
            return;
        };
        let Some(path) = contents.path_at(index).map(std::path::Path::to_path_buf) else {
            return;
        };
        let file = contents.folders.get(index).is_none();
        self.menu = Some(menus::Popup::list(position, index, path, file));
        self.submenu_open = false;
        cx.notify();
    }
}
#[cfg(test)]
mod tests {
    use super::{tree_name_command, tree_toggle_command, visible, visible_nav};
    use pixhive_application::viewing::{NavGroup, ViewerCommand};
    #[test]
    fn visible_rows_include_partial_edges_and_clamp_after_resize() {
        let mut y = 170.;
        assert_eq!(visible(100, 4, 180., 172., &mut y), 0..12);
        y = 9999.;
        assert_eq!(visible(10, 4, 172., 172., &mut y), 8..10);
        assert_eq!(visible(10, 6, 400., 172., &mut y), 0..10);
        assert_eq!(y, 0.);
        y = 332.;
        assert_eq!(visible(10, 2, 332., 332., &mut y), 2..4);
    }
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
}
