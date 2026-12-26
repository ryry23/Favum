mod state;

use super::*;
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

    pub(super) fn entry_label(&self, path: &Path) -> String {
        let name = path
            .file_name()
            .unwrap_or(path.as_os_str())
            .to_string_lossy()
            .into_owned();
        let target_name = path.file_name();
        let duplicate = self
            .service
            .view_model()
            .roots()
            .filter(|peer| peer.file_name() == target_name)
            .take(2)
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

    fn on_library_click(&mut self, path: &Path, cx: &mut Context<Self>) {
        let toggle = {
            let selected = nav_item::is_nav_selected(self.active_nav_target().as_ref(), path, path);
            let vm = self.service.view_model();
            let expanded = vm.is_expanded(path, path);
            let known = vm.tree_known(path);
            let empty = known && vm.tree_folders(path).is_empty();
            nav_tree::should_toggle_on_tree_click(selected, expanded, known, empty)
        };
        self.command(ViewerCommand::OpenLibrary(path.to_path_buf()), cx);
        if toggle {
            self.command(ViewerCommand::ToggleBranch(path.to_path_buf()), cx);
        }
    }

    fn attach_library_drag(
        &self,
        row: Stateful<Div>,
        i: usize,
        sticky: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let dragging = !sticky
            && self
                .sidebar
                .read(cx)
                .root_drag()
                .is_some_and(|d| d.moving && d.from == i);
        row.when(dragging, |d| d.opacity(theme::OPACITY_DRAGGING))
            .when(!sticky, |d| {
                d.on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |v, event: &MouseDownEvent, _, cx| {
                        if !v.service.view_model().is_picking() {
                            v.sidebar.update(cx, |s, _| {
                                s.begin_root_drag(i, f32::from(event.position.y));
                            });
                        }
                    }),
                )
            })
    }

    pub(super) fn library_row(
        &self,
        i: usize,
        path: PathBuf,
        sticky: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let label = self.entry_label(&path);
        let active = self.active_nav_target();
        let selected = nav_item::is_nav_selected(active.as_ref(), &path, &path);
        let open = self.service.view_model().is_expanded(&path, &path);
        let known_empty = self.service.view_model().tree_known(&path)
            && self.service.view_model().tree_folders(&path).is_empty();
        let pending = self.service.view_model().tree_pending(&path);
        let toggle = path.clone();
        let tooltip_path = path.clone();
        let mut row = ui::nav_pill(
            (if sticky { "sticky-library" } else { "library" }, i),
            selected,
        )
        .px(px(4.))
        .gap_1();
        row = self.attach_library_drag(row, i, sticky, cx);
        row = row
            .tooltip(move |_, cx| {
                let text = dunce::simplified(&tooltip_path)
                    .to_string_lossy()
                    .into_owned();
                ui::tip_view(text, cx)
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
        let toggle_view = cx.entity().downgrade();
        let toggle_id = (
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
        );
        row = row.child(ui::nav_toggle_button(
            toggle_id,
            pending,
            known_empty,
            open,
            move |_, cx| {
                let _ = toggle_view.update(cx, |v, cx| {
                    cx.stop_propagation();
                    v.command(ViewerCommand::ToggleBranch(toggle.clone()), cx);
                });
            },
        ));
        row = row
            .text_color(rgb(if selected {
                theme::text_primary()
            } else {
                theme::text_nav_root()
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
                        if v.sidebar.update(cx, |s, _| s.take_suppress_click()) {
                            return;
                        }
                        v.on_library_click(&path, cx);
                    })),
            );
        ui::nav_pill_frame(theme::ROW_HEIGHT)
            .child(row)
            .into_any_element()
    }
}
