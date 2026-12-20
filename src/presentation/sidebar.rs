use super::*;
use crate::application::viewing::NavGroup;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy)]
struct NavSpec {
    star: bool,
    group: NavGroup,
    open_with: fn(PathBuf) -> ViewerCommand,
    middle: fn(PathBuf) -> ViewerCommand,
    menu: fn(PathBuf) -> menus::MenuTarget,
}
pub(super) const SAND: u32 = 0xc9b8a8;
pub(super) const RULE: u32 = 0x48494c;

fn nav_name_command(open_with: fn(PathBuf) -> ViewerCommand, path: PathBuf) -> ViewerCommand {
    open_with(path)
}
fn nav_toggle_command(group: NavGroup, path: PathBuf) -> ViewerCommand {
    ViewerCommand::ToggleBranch { group, path }
}

fn path_id(path: &Path) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    path.hash(&mut hasher);
    hasher.finish()
}

pub(super) fn glyph(icon: &'static str, size: f32) -> Div {
    div()
        .font_family("Segoe MDL2 Assets")
        .text_size(px(size))
        .child(icon)
}

impl Viewer {
    pub(super) fn group_heading(&self, group: NavGroup, cx: &mut Context<Self>) -> AnyElement {
        let open = self.service.group_open(group);
        let selected = group == NavGroup::Favorites && self.service.favorites_list();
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
            .text_size(px(11.))
            .text_color(rgb(if selected {
                theme::TEXT_PRIMARY
            } else {
                theme::TEXT_MUTED
            }))
            .child(
                div()
                    .id(match group {
                        NavGroup::Favorites => "toggle-favorites",
                        NavGroup::Opened => "toggle-opened",
                    })
                    .w(px(23.))
                    .flex()
                    .justify_center()
                    .cursor_pointer()
                    .child(if open { "▾" } else { "▸" })
                    .on_click(cx.listener(move |v, _, _, cx| {
                        cx.stop_propagation();
                        v.command(ViewerCommand::ToggleGroup(group), cx);
                    })),
            )
            .child(
                div()
                    .id(match group {
                        NavGroup::Favorites => "favorites-heading",
                        NavGroup::Opened => "opened-heading",
                    })
                    .flex_1()
                    .cursor_pointer()
                    .child(label)
                    .on_click(cx.listener(move |v, _, _, cx| {
                        if group == NavGroup::Favorites {
                            v.command(ViewerCommand::OpenFavoritesIndex, cx);
                        }
                    })),
            );
        if group == NavGroup::Favorites
            && let Some(current) = self.service.folder().cloned()
        {
            let marked = self.service.favorites().any(|p| p == &current);
            header = header.child(
                div()
                    .id("pin-current")
                    .cursor_pointer()
                    .p_1()
                    .text_color(rgb(if marked { SAND } else { 0xb2b2b2 }))
                    .hover(|s| s.text_color(rgb(0xffffff)))
                    .child(glyph(if marked { "\u{e735}" } else { "\u{e734}" }, 15.))
                    .on_click(cx.listener(move |v, _, _, cx| {
                        cx.stop_propagation();
                        v.command(ViewerCommand::AddFavorite(current.clone()), cx)
                    })),
            );
        }
        header.into_any_element()
    }
    fn entry_label(&self, peers: &[PathBuf], path: &Path, hovered: bool) -> String {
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
        if duplicate && hovered {
            dunce::simplified(path).to_string_lossy().into_owned()
        } else if duplicate {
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
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let peers: Vec<_> = self.service.favorites().cloned().collect();
        let hovered = self.hover_favorite.as_ref() == Some(&path);
        let label = self.entry_label(&peers, &path, hovered);
        self.nav_row(
            ("favorite", i),
            path,
            label,
            NavSpec {
                star: true,
                group: NavGroup::Favorites,
                open_with: ViewerCommand::OpenFavorite,
                middle: ViewerCommand::BackgroundFavorite,
                menu: menus::MenuTarget::Favorite,
            },
            cx,
        )
    }
    pub(super) fn opened_row(&self, i: usize, path: PathBuf, cx: &mut Context<Self>) -> AnyElement {
        let peers: Vec<_> = self.service.opened().cloned().collect();
        let hovered = self.hover_favorite.as_ref() == Some(&path);
        let label = self.entry_label(&peers, &path, hovered);
        self.nav_row(
            ("opened", i),
            path,
            label,
            NavSpec {
                star: false,
                group: NavGroup::Opened,
                open_with: ViewerCommand::OpenOpened,
                middle: ViewerCommand::BackgroundOpened,
                menu: menus::MenuTarget::Registered,
            },
            cx,
        )
    }
    fn nav_row(
        &self,
        id: impl Into<ElementId>,
        path: PathBuf,
        label: String,
        spec: NavSpec,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let selected = self.service.folder() == Some(&path)
            || (spec.group == NavGroup::Favorites
                && self.service.root() == Some(&path)
                && !self.service.favorites_list());
        let open = self.service.is_expanded(spec.group, &path, &path);
        let known_empty =
            self.service.tree_known(&path) && self.service.tree_folders(&path).is_empty();
        let pending = self.service.tree_pending(&path);
        let toggle = path.clone();
        let group = spec.group;
        let mut row = div()
            .id(id)
            .flex_none()
            .h(px(28.))
            .mx(px(6.))
            .flex()
            .items_center()
            .px_2()
            .gap_1()
            .rounded(px(theme::RADIUS_UI))
            .bg(rgb(if selected {
                theme::BG_ACTIVE
            } else {
                theme::BG_SIDEBAR
            }))
            .hover(|s| {
                if selected {
                    s
                } else {
                    s.bg(rgb(theme::BG_HOVER))
                }
            })
            .on_hover(cx.listener({
                let target = path.clone();
                move |v, over: &bool, _, cx| {
                    if *over {
                        v.hover_favorite = Some(target.clone());
                    } else if v.hover_favorite.as_ref() == Some(&target) {
                        v.hover_favorite = None;
                    }
                    cx.notify();
                }
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener({
                    let folder = path.clone();
                    move |v, event: &MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        if !v.service.is_picking() {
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
        if pending {
            row = row.child(div().w(px(23.)).flex().justify_center().child("…"));
        } else if known_empty {
            row = row.child(div().w(px(23.)));
        } else {
            row = row.child(
                div()
                    .id(("nav-toggle", path_id(&path)))
                    .w(px(23.))
                    .flex()
                    .justify_center()
                    .text_color(rgb(0x999999))
                    .cursor_pointer()
                    .child(if open { "▾" } else { "▸" })
                    .on_click(cx.listener(move |v, _, _, cx| {
                        cx.stop_propagation();
                        v.command(nav_toggle_command(group, toggle.clone()), cx);
                    })),
            );
        }
        if spec.star {
            row = row.child(glyph("\u{e735}", 12.).text_color(rgb(SAND)));
        }
        row.text_color(rgb(if selected {
            theme::TEXT_PRIMARY
        } else {
            theme::TEXT_MUTED
        }))
        .child(
            div()
                .id(("nav-name", path_id(&path)))
                .flex_1()
                .min_w_0()
                .truncate()
                .cursor_pointer()
                .child(label)
                .on_click(cx.listener(move |v, _, _, cx| {
                    v.command(nav_name_command(spec.open_with, path.clone()), cx);
                })),
        )
        .into_any_element()
    }
}
pub(super) fn media_icon() -> Div {
    let ink = rgb(0xa7a7a7);
    div()
        .relative()
        .flex_none()
        .w(px(52.))
        .h(px(40.))
        .child(
            div()
                .absolute()
                .top(px(4.))
                .left(px(2.))
                .w(px(48.))
                .h(px(32.))
                .border_1()
                .border_color(ink),
        )
        .child(
            div()
                .absolute()
                .top(px(14.))
                .left(px(20.))
                .w(px(12.))
                .h(px(12.))
                .border_1()
                .border_color(ink),
        )
}
pub(super) fn document_icon() -> Div {
    let ink = rgb(0xa7a7a7);
    div()
        .relative()
        .flex_none()
        .w(px(42.))
        .h(px(52.))
        .child(
            div()
                .absolute()
                .top(px(4.))
                .left_0()
                .w(px(36.))
                .h(px(48.))
                .border_1()
                .border_color(ink),
        )
        .child(
            div()
                .absolute()
                .top_0()
                .left(px(6.))
                .w(px(36.))
                .h(px(48.))
                .border_1()
                .bg(rgb(0x171717))
                .border_color(ink),
        )
}
pub(super) fn folder_icon(large: bool, selected: bool) -> Div {
    let ink = rgb(if selected || large { SAND } else { 0xa7a7a7 });
    if !large {
        return div()
            .flex_none()
            .w(px(15.))
            .h(px(12.))
            .child(div().w(px(7.)).h(px(3.)).rounded_t(px(1.)).bg(ink))
            .child(div().w_full().h(px(9.)).rounded_b(px(1.)).bg(ink));
    }
    let (w, h, lip, stroke) = (54., 39., 7., 2.);
    div()
        .relative()
        .flex_none()
        .w(px(w))
        .h(px(h))
        .child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .w(px((w * 0.44_f32).round()))
                .h(px(lip))
                .border_t(px(stroke))
                .border_x(px(stroke))
                .rounded_t(px(stroke))
                .border_color(ink),
        )
        .child(
            div()
                .absolute()
                .top(px(lip))
                .left_0()
                .right_0()
                .bottom_0()
                .border(px(stroke))
                .rounded(px(stroke))
                .border_color(ink)
                .bg(rgb(0x282522)),
        )
}

#[cfg(test)]
mod tests {
    use super::{nav_name_command, nav_toggle_command};
    use crate::application::viewing::{NavGroup, ViewerCommand};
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
