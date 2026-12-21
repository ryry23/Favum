mod state;

use super::*;
use state::FullPathTip;
pub(crate) use state::Sidebar;
use std::path::{Path, PathBuf};

impl Viewer {
    pub(super) fn active_nav_target(&self) -> Option<(PathBuf, PathBuf)> {
        if self.service.view_model().is_home() {
            return None;
        }
        let root = self.service.view_model().root()?;
        let folder = self.service.view_model().folder()?;
        if !self.service.view_model().roots().any(|p| p == root) {
            return None;
        }
        Some((root.clone(), folder.clone()))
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

    #[expect(
        clippy::too_many_lines,
        reason = "サイドバー1行分の GPUI 組み立てとイベント登録が一体化している"
    )]
    pub(super) fn library_row(
        &self,
        i: usize,
        path: PathBuf,
        sticky: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let peers: Vec<_> = self.service.view_model().roots().cloned().collect();
        let label = self.entry_label(&peers, &path);
        let active = self.active_nav_target();
        let selected = nav_item::is_nav_selected(active.as_ref(), &path, &path);
        let open = self.service.view_model().is_expanded(&path, &path);
        let known_empty = self.service.view_model().tree_known(&path)
            && self.service.view_model().tree_folders(&path).is_empty();
        let pending = self.service.view_model().tree_pending(&path);
        let toggle = path.clone();
        let full_path = dunce::simplified(&path).to_string_lossy().into_owned();
        let mut row = div()
            .id((if sticky { "sticky-library" } else { "library" }, i))
            .relative()
            .flex_none()
            .h(px(28.))
            .w_full()
            .flex()
            .items_center()
            .pl(px(layout::ROOT_INDENT))
            .pr_2()
            .gap_1()
            .text_size(px(13.))
            .bg(rgb(nav_item::nav_bg(selected)))
            .hover(|s| {
                if selected {
                    s
                } else {
                    s.bg(rgb(theme::BG_ACTIVE))
                }
            })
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
                                target: Some(menus::MenuTarget::Library(folder.clone())),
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
                    move |v, _, _, cx| {
                        cx.stop_propagation();
                        v.command(ViewerCommand::BackgroundLibrary(target.clone()), cx);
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
                            &path,
                            &path,
                        ),
                    ))
                    .w(px(23.))
                    .h_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(theme::RADIUS_CARD))
                    .text_color(rgb(theme::TEXT_SUBTLE))
                    .hover(|s| {
                        s.bg(rgb(theme::BG_ICON_HOVER))
                            .text_color(rgb(theme::TEXT_PRIMARY))
                    })
                    .cursor_pointer()
                    .child(if open { "▾" } else { "▸" })
                    .on_click(cx.listener(move |v, _, _, cx| {
                        cx.stop_propagation();
                        v.command(ViewerCommand::ToggleBranch(toggle.clone()), cx);
                    })),
            );
        }
        row = row
            .text_color(rgb(if selected {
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
                            let expanded = vm.is_expanded(&path, &path);
                            let known = vm.tree_known(&path);
                            let empty = known && vm.tree_folders(&path).is_empty();
                            nav_tree::should_expand_on_tree_click(expanded, known, empty)
                        };
                        v.command(ViewerCommand::OpenLibrary(path.clone()), cx);
                        if expand {
                            v.command(ViewerCommand::ToggleBranch(path.clone()), cx);
                        }
                    })),
            );
        row.into_any_element()
    }
}
