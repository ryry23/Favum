// 左ナビ（お気に入り・開いたフォルダ）の描画とリサイズ・ホバー状態を1つの Entity にまとめている。
// GPUI のメソッドチェーンで縦に長いが、単一の責務のため分割しない。
use super::*;
use pixhive_application::viewing::NavGroup;
use std::path::{Path, PathBuf};

pub(super) struct Sidebar {
    hover_favorite: Option<(NavGroup, PathBuf)>,
    width: f32,
    resizing: bool,
}

impl Sidebar {
    pub(super) fn width(&self) -> f32 {
        self.width
    }
    pub(super) fn is_resizing(&self) -> bool {
        self.resizing
    }
    pub(super) fn start_resizing(&mut self) {
        self.resizing = true;
    }
    pub(super) fn stop_resizing(&mut self) {
        self.resizing = false;
    }
    pub(super) fn drag_width(&mut self, x: f32, still_resizing: bool) -> bool {
        self.resizing = still_resizing;
        if still_resizing {
            self.width = x;
        }
        still_resizing
    }
}

impl Default for Sidebar {
    fn default() -> Self {
        Self {
            hover_favorite: None,
            width: 220.,
            resizing: false,
        }
    }
}

impl EventEmitter<ViewerCommand> for Sidebar {}

#[derive(Clone, Copy)]
struct NavSpec {
    star: bool,
    group: NavGroup,
    open_with: fn(PathBuf) -> ViewerCommand,
    middle: fn(PathBuf) -> ViewerCommand,
    menu: fn(PathBuf) -> menus::MenuTarget,
}
fn nav_name_command(open_with: fn(PathBuf) -> ViewerCommand, path: PathBuf) -> ViewerCommand {
    open_with(path)
}
fn nav_toggle_command(group: NavGroup, path: PathBuf) -> ViewerCommand {
    ViewerCommand::ToggleBranch { group, path }
}

impl Viewer {
    pub(super) fn active_nav_target(&self) -> Option<(NavGroup, PathBuf, PathBuf)> {
        if self.service.view_model().favorites_list() || self.service.view_model().opened_list() {
            return None;
        }
        let root = self.service.view_model().root()?;
        let folder = self.service.view_model().folder()?;
        let group = if self.service.view_model().favorites().any(|p| p == root) {
            NavGroup::Favorites
        } else if self.service.view_model().opened().any(|p| p == root) {
            NavGroup::Opened
        } else {
            return None;
        };
        Some((group, root.clone(), folder.clone()))
    }
    pub(super) fn group_heading(
        &self,
        group: NavGroup,
        sticky: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let open = self.service.view_model().group_open(group);
        let selected = match group {
            NavGroup::Favorites => self.service.view_model().favorites_list(),
            NavGroup::Opened => self.service.view_model().opened_list(),
        };
        let label = match group {
            NavGroup::Favorites => "お気に入り",
            NavGroup::Opened => "フォルダ",
        };
        let mut header = div()
            .flex_none()
            .h(px(36.))
            .w_full()
            .flex()
            .items_center()
            .px_2()
            .gap_1()
            .bg(rgb(if selected {
                theme::BG_ACTIVE
            } else {
                theme::BG_SIDEBAR
            }))
            .text_size(px(11.5))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(rgb(if selected {
                theme::TEXT_PRIMARY
            } else {
                theme::TEXT_NAV_HEADING
            }))
            .child(
                div()
                    .id(match (sticky, group) {
                        (false, NavGroup::Favorites) => "toggle-favorites",
                        (false, NavGroup::Opened) => "toggle-opened",
                        (true, NavGroup::Favorites) => "sticky-toggle-favorites",
                        (true, NavGroup::Opened) => "sticky-toggle-opened",
                    })
                    .w(px(23.))
                    .h_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(4.))
                    .hover(|s| {
                        s.bg(rgb(theme::BG_ICON_HOVER))
                            .text_color(rgb(theme::TEXT_PRIMARY))
                    })
                    .cursor_pointer()
                    .child(if open { "▾" } else { "▸" })
                    .on_click(cx.listener(move |v, _, _, cx| {
                        cx.stop_propagation();
                        v.command(ViewerCommand::ToggleGroup(group), cx);
                    })),
            )
            .child(
                div()
                    .id(match (sticky, group) {
                        (false, NavGroup::Favorites) => "favorites-heading",
                        (false, NavGroup::Opened) => "opened-heading",
                        (true, NavGroup::Favorites) => "sticky-favorites-heading",
                        (true, NavGroup::Opened) => "sticky-opened-heading",
                    })
                    .flex_1()
                    .h_full()
                    .flex()
                    .items_center()
                    .gap_1p5()
                    .cursor_pointer()
                    .when(group == NavGroup::Favorites, |d| {
                        d.child(icons::folder_icon(false, selected))
                    })
                    .child(label)
                    .on_click(cx.listener(move |v, _, _, cx| {
                        let cmd = match group {
                            NavGroup::Favorites => ViewerCommand::OpenFavoritesIndex,
                            NavGroup::Opened => ViewerCommand::OpenOpenedIndex,
                        };
                        v.command(cmd, cx);
                    })),
            );
        if group == NavGroup::Favorites
            && let Some(current) = self.service.view_model().folder().cloned()
        {
            let marked = self.service.view_model().favorites().any(|p| p == &current);
            header = header.child(
                div()
                    .id(if sticky {
                        "sticky-pin-current"
                    } else {
                        "pin-current"
                    })
                    .cursor_pointer()
                    .p_1()
                    .text_color(rgb(if marked { theme::SAND } else { 0xb2b2b2 }))
                    .hover(|s| s.text_color(rgb(theme::TEXT_WHITE)))
                    .child(icons::glyph(
                        if marked { "\u{e735}" } else { "\u{e734}" },
                        15.,
                    ))
                    .on_click(cx.listener(move |v, _, _, cx| {
                        cx.stop_propagation();
                        v.command(ViewerCommand::ToggleFavorite(current.clone()), cx)
                    })),
            );
        }
        header.into_any_element()
    }
    fn entry_label(&self, peers: &[PathBuf], path: &Path) -> String {
        let name = path
            .file_name()
            .unwrap_or(path.as_os_str())
            .to_string_lossy()
            .into_owned();
        let duplicate = peers
            .iter()
            .filter(|peer| peer.file_name() == path.file_name())
            .count()
            > 1;
        if duplicate {
            path.parent()
                .and_then(|parent| parent.file_name())
                .map(|parent| format!("{name} — {}", parent.to_string_lossy()))
                .unwrap_or(name)
        } else {
            name
        }
    }
    pub(super) fn favorite_row(
        &self,
        i: usize,
        path: PathBuf,
        sticky: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let peers: Vec<_> = self.service.view_model().favorites().cloned().collect();
        let label = self.entry_label(&peers, &path);
        self.nav_row(
            (
                if sticky {
                    "sticky-favorite"
                } else {
                    "favorite"
                },
                i,
            ),
            path,
            label,
            NavSpec {
                star: true,
                group: NavGroup::Favorites,
                open_with: ViewerCommand::OpenFavorite,
                middle: ViewerCommand::BackgroundFavorite,
                menu: menus::MenuTarget::Favorite,
            },
            sticky,
            cx,
        )
    }
    pub(super) fn opened_row(
        &self,
        i: usize,
        path: PathBuf,
        sticky: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let peers: Vec<_> = self.service.view_model().opened().cloned().collect();
        let label = self.entry_label(&peers, &path);
        self.nav_row(
            (if sticky { "sticky-opened" } else { "opened" }, i),
            path,
            label,
            NavSpec {
                star: false,
                group: NavGroup::Opened,
                open_with: ViewerCommand::OpenOpened,
                middle: ViewerCommand::BackgroundOpened,
                menu: menus::MenuTarget::Registered,
            },
            sticky,
            cx,
        )
    }
    #[expect(
        clippy::too_many_lines,
        reason = "左ナビ1行分の GPUI 組み立てとイベント登録が一体化している"
    )]
    fn nav_row(
        &self,
        id: impl Into<ElementId>,
        path: PathBuf,
        label: String,
        spec: NavSpec,
        sticky: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let active = self.active_nav_target();
        let selected = nav_item::is_nav_selected(active.as_ref(), spec.group, &path, &path);
        let open = self
            .service
            .view_model()
            .is_expanded(spec.group, &path, &path);
        let known_empty = self.service.view_model().tree_known(&path)
            && self.service.view_model().tree_folders(&path).is_empty();
        let pending = self.service.view_model().tree_pending(&path);
        let toggle = path.clone();
        let group = spec.group;
        let full_path = dunce::simplified(&path).to_string_lossy().into_owned();
        let mut row = div()
            .id(id)
            .relative()
            .flex_none()
            .h(px(28.))
            .w_full()
            .flex()
            .items_center()
            .pl(px(8. + layout::ROOT_INDENT))
            .pr_2()
            .gap_1()
            .text_size(px(13.))
            .bg(rgb(nav_item::nav_bg(spec.group, selected)))
            .hover(|s| {
                if selected {
                    s
                } else {
                    s.bg(rgb(theme::BG_NAV_HOVER))
                }
            })
            .on_hover(cx.listener({
                let target = (spec.group, path.clone());
                move |v, over: &bool, _, cx| {
                    v.sidebar.update(cx, |s, _| {
                        if *over {
                            s.hover_favorite = Some(target.clone());
                        } else if s.hover_favorite.as_ref() == Some(&target) {
                            s.hover_favorite = None;
                        }
                    });
                    cx.notify();
                }
            }))
            .tooltip(move |_, cx| {
                let text = full_path.clone();
                cx.new(|_| FullPathTip(text)).into()
            })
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
                                target: Some((spec.menu)(folder.clone())),
                            });
                            v.submenu_open = false;
                            cx.notify();
                        }
                    }
                }),
            )
            .on_mouse_down(
                MouseButton::Middle,
                cx.listener({
                    let target = path.clone();
                    let middle = spec.middle;
                    move |v, _, _, cx| {
                        cx.stop_propagation();
                        v.command(middle(target.clone()), cx);
                    }
                }),
            );
        if selected {
            row = row.child(
                div()
                    .absolute()
                    .left_0()
                    .top_0()
                    .bottom_0()
                    .w(px(2.))
                    .bg(rgb(theme::SAND)),
            );
        }
        row = row.child(
            div()
                .absolute()
                .left(px(layout::ROOT_LINE_LEFT))
                .top_0()
                .bottom_0()
                .w(px(1.))
                .bg(rgb(nav_item::rule_color(spec.group))),
        );
        if pending {
            row = row.child(div().w(px(23.)).flex().justify_center().child("…"));
        } else if known_empty {
            row = row.child(div().w(px(23.)));
        } else {
            row = row.child(
                div()
                    .id((
                        "nav-toggle",
                        nav_item::nav_id(
                            if sticky {
                                "sticky-nav-toggle"
                            } else {
                                "nav-toggle"
                            },
                            group,
                            &path,
                            &path,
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
                        v.command(nav_toggle_command(group, toggle.clone()), cx);
                    })),
            );
        }
        if spec.star {
            row = row.child(icons::glyph("\u{e735}", 12.).text_color(rgb(theme::SAND)));
        }
        row.text_color(rgb(if selected {
            theme::TEXT_PRIMARY
        } else {
            theme::TEXT_NAV_ROOT
        }))
        .when(selected, |d| d.font_weight(FontWeight::SEMIBOLD))
        .child(
            div()
                .id((
                    "nav-name",
                    nav_item::nav_id(
                        if sticky {
                            "sticky-nav-name"
                        } else {
                            "nav-name"
                        },
                        group,
                        &path,
                        &path,
                    ),
                ))
                .flex_1()
                .h_full()
                .flex()
                .items_center()
                .min_w_0()
                .truncate()
                .cursor_pointer()
                .child(label)
                .on_click(cx.listener(move |v, _, _, cx| {
                    let expand = {
                        let vm = v.service.view_model();
                        let expanded = vm.is_expanded(group, &path, &path);
                        let known = vm.tree_known(&path);
                        let empty = known && vm.tree_folders(&path).is_empty();
                        nav_tree::should_expand_on_tree_click(expanded, known, empty)
                    };
                    v.command(nav_name_command(spec.open_with, path.clone()), cx);
                    if expand {
                        v.command(nav_toggle_command(group, path.clone()), cx);
                    }
                })),
        )
        .into_any_element()
    }
}

struct FullPathTip(String);

impl Render for FullPathTip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .px_2()
            .py_1()
            .rounded(px(4.))
            .bg(rgb(theme::BG_TOOLTIP))
            .border_1()
            .border_color(rgb(theme::BORDER_TOOLTIP))
            .text_size(px(12.))
            .text_color(rgb(theme::TEXT_PRIMARY))
            .child(self.0.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::{nav_name_command, nav_toggle_command};
    use pixhive_application::viewing::{NavGroup, ViewerCommand};
    use std::path::PathBuf;

    #[test]
    fn nav_name_click_opens_without_toggling() {
        let path = PathBuf::from("photos");
        assert_eq!(
            nav_name_command(ViewerCommand::OpenOpened, path.clone()),
            ViewerCommand::OpenOpened(path.clone())
        );
        assert_eq!(
            nav_name_command(ViewerCommand::OpenFavorite, path.clone()),
            ViewerCommand::OpenFavorite(path.clone())
        );
        assert_eq!(
            nav_toggle_command(NavGroup::Opened, path.clone()),
            ViewerCommand::ToggleBranch {
                group: NavGroup::Opened,
                path
            }
        );
    }
}
