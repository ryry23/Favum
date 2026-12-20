use super::*;
use pixhive_application::viewing::NavGroup;
#[derive(Clone)]
pub(super) enum MenuTarget {
    TreeFolder(std::path::PathBuf),
    ListFolder {
        index: usize,
        path: std::path::PathBuf,
    },
    ListFile {
        index: usize,
        path: std::path::PathBuf,
    },
    Registered(std::path::PathBuf),
    Favorite(std::path::PathBuf),
    Tab {
        index: usize,
        path: Option<std::path::PathBuf>,
        file: bool,
    },
}
pub(super) struct Popup {
    pub main_menu: bool,
    pub position: Point<Pixels>,
    pub target: Option<MenuTarget>,
}
impl Popup {
    pub fn main(position: Point<Pixels>) -> Self {
        Self {
            main_menu: true,
            ..Self::new(position)
        }
    }
    pub fn new(position: Point<Pixels>) -> Self {
        Self {
            main_menu: false,
            position,
            target: None,
        }
    }
    pub fn tab(
        position: Point<Pixels>,
        index: usize,
        path: Option<std::path::PathBuf>,
        file: bool,
    ) -> Self {
        Self {
            main_menu: false,
            position,
            target: Some(MenuTarget::Tab { index, path, file }),
        }
    }
    pub fn list(
        position: Point<Pixels>,
        index: usize,
        path: std::path::PathBuf,
        file: bool,
    ) -> Self {
        Self {
            main_menu: false,
            position,
            target: Some(if file {
                MenuTarget::ListFile { index, path }
            } else {
                MenuTarget::ListFolder { index, path }
            }),
        }
    }
}
fn submenu(label: &'static str, cx: &mut Context<Viewer>) -> Stateful<Div> {
    item("submenu", label)
        .child("▶")
        .on_hover(cx.listener(|v, over: &bool, _, cx| {
            if *over && !v.submenu_open {
                v.submenu_open = true;
                cx.notify();
            }
        }))
        .on_click(cx.listener(|v, _, _, cx| {
            v.submenu_open = true;
            cx.notify();
        }))
}
const RECENT_MENU: f32 = 208.;
fn separator() -> Div {
    div().h(px(1.)).bg(rgb(0x48494c))
}
fn wrapped_path(path: &std::path::Path) -> String {
    let label = dunce::simplified(path)
        .to_string_lossy()
        .replace(['\\', '/'], std::path::MAIN_SEPARATOR_STR);
    label.replace(
        std::path::MAIN_SEPARATOR,
        &format!("{}\u{200b}", std::path::MAIN_SEPARATOR),
    )
}
fn recent_row(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Stateful<Div> {
    div()
        .id(id)
        .min_h(px(32.))
        .px_2()
        .py_1()
        .flex()
        .items_center()
        .cursor_pointer()
        .whitespace_normal()
        .hover(|d| d.bg(rgb(0x36312d)))
        .child(label.into())
}
fn item(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Stateful<Div> {
    div()
        .id(id)
        .h(px(32.))
        .justify_between()
        .whitespace_nowrap()
        .px_2()
        .flex()
        .items_center()
        .cursor_pointer()
        .hover(|d| d.bg(rgb(0x36312d)))
        .child(label.into())
}
fn panel(x: f32, y: f32) -> Div {
    panel_width(x, y, 180.)
}
fn panel_width(x: f32, y: f32, width: f32) -> Div {
    div()
        .absolute()
        .left(px(x))
        .top(px(y))
        .w(px(width))
        .p_1()
        .bg(rgb(0x28292c))
        .bg(rgb(0x202020))
        .rounded_md()
        .text_size(px(13.))
        .border_1()
        .border_color(rgb(0x47494c))
        .occlude()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
}
impl Viewer {
    pub(super) fn popup(
        &self,
        popup: &Popup,
        w: f32,
        h: f32,
        fullscreen: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let pos = popup.position;
        let viewing =
            !popup.main_menu && popup.target.is_none() && self.service.view_model().state().viewing;
        let reserve = match &popup.target {
            Some(MenuTarget::TreeFolder(_)) => 76.,
            Some(MenuTarget::Registered(_)) => 128.,
            Some(MenuTarget::Favorite(_)) => 112.,
            Some(MenuTarget::ListFolder { .. }) => 112.,
            Some(MenuTarget::ListFile { .. }) => 80.,
            Some(MenuTarget::Tab { path, .. }) => {
                if path.is_some() {
                    80.
                } else {
                    44.
                }
            }
            None if popup.main_menu => 112.,
            None if viewing => 188.,
            None => 80.,
        };
        let x = f32::from(pos.x).min((w - if viewing { 360. } else { 182. }).max(0.));
        let y = f32::from(pos.y).min((h - reserve).max(0.));
        let mut overlay = div()
            .absolute()
            .inset_0()
            .text_sm()
            .on_mouse_down(
                MouseButton::Middle,
                cx.listener(|v, _, window, cx| {
                    if v.service.view_model().state().viewing
                        && !v.service.view_model().is_picking()
                    {
                        cx.stop_propagation();
                        v.escape(window, cx);
                    }
                }),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|v, _, _, cx| {
                    v.menu = None;
                    v.submenu_open = false;
                    cx.stop_propagation();
                    cx.notify();
                }),
            );
        let mut menu = panel(x, y);
        if let Some(target) = popup.target.clone() {
            return match target {
                MenuTarget::Registered(folder) => {
                    let open_bg = folder.clone();
                    let reveal = folder.clone();
                    let remove = folder.clone();
                    if self.service.view_model().tree_open() == Some(&folder) {
                        menu = menu.child(item("collapse", "折りたたむ").on_click(cx.listener(
                            |v, _, _, cx| {
                                v.command(ViewerCommand::CollapseTree(NavGroup::Opened), cx)
                            },
                        )));
                    }
                    overlay.child(
                        menu.child(item("registered-new-tab", "新しいタブで開く").on_click(
                            cx.listener(move |v, _, _, cx| {
                                v.command(ViewerCommand::BackgroundOpened(open_bg.clone()), cx)
                            }),
                        ))
                        .child(
                            item("registered-explorer", "エクスプローラで開く").on_click(
                                cx.listener(move |v, _, _, cx| {
                                    v.command(ViewerCommand::OpenInExplorer(reveal.clone()), cx)
                                }),
                            ),
                        )
                        .child(separator())
                        .child(item("unlist", "一覧から外す").on_click(cx.listener(
                            move |v, _, _, cx| {
                                v.command(ViewerCommand::RemoveOpened(remove.clone()), cx)
                            },
                        ))),
                    )
                }
                MenuTarget::Favorite(folder) => {
                    let open_bg = folder.clone();
                    let reveal = folder.clone();
                    let remove = folder.clone();
                    if self
                        .service
                        .view_model()
                        .is_expanded(NavGroup::Favorites, &folder, &folder)
                    {
                        menu = menu.child(item("collapse-favorite", "折りたたむ").on_click(
                            cx.listener(|v, _, _, cx| {
                                v.command(ViewerCommand::CollapseTree(NavGroup::Favorites), cx)
                            }),
                        ));
                    }
                    overlay.child(
                        menu.child(item("favorite-new-tab", "新しいタブで開く").on_click(
                            cx.listener(move |v, _, _, cx| {
                                v.command(ViewerCommand::BackgroundFavorite(open_bg.clone()), cx)
                            }),
                        ))
                        .child(item("favorite-explorer", "エクスプローラで開く").on_click(
                            cx.listener(move |v, _, _, cx| {
                                v.command(ViewerCommand::OpenInExplorer(reveal.clone()), cx)
                            }),
                        ))
                        .child(
                            item("unfavorite", "お気に入りから外す").on_click(cx.listener(
                                move |v, _, _, cx| {
                                    v.command(ViewerCommand::RemoveFavorite(remove.clone()), cx)
                                },
                            )),
                        ),
                    )
                }
                MenuTarget::TreeFolder(folder) => {
                    let open_bg = folder.clone();
                    let path = folder.clone();
                    let label = if self.service.view_model().favorites().any(|p| p == &path) {
                        "お気に入りから外す"
                    } else {
                        "お気に入りに追加"
                    };
                    menu = menu.child(item("tree-new-tab", "新しいタブで開く").on_click(
                        cx.listener(move |v, _, _, cx| {
                            v.command(ViewerCommand::BackgroundFolder(open_bg.clone()), cx)
                        }),
                    ));
                    menu = menu.child(item("favorite-toggle", label).on_click(cx.listener(
                        move |v, _, _, cx| {
                            v.command(ViewerCommand::ToggleFavorite(path.clone()), cx)
                        },
                    )));

                    overlay.child(
                        menu.child(
                            item("explorer", "エクスプローラで開く").on_click(cx.listener(
                                move |v, _, _, cx| {
                                    v.command(ViewerCommand::OpenInExplorer(folder.clone()), cx)
                                },
                            )),
                        ),
                    )
                }
                MenuTarget::ListFolder { index, path } => {
                    let reveal = path.clone();
                    let favorite = path;
                    let label = if self
                        .service
                        .view_model()
                        .favorites()
                        .any(|p| p == &favorite)
                    {
                        "お気に入りから外す"
                    } else {
                        "お気に入りに追加"
                    };
                    overlay.child(
                        menu.child(item("list-open", "開く").on_click(cx.listener(
                            move |v, _, _, cx| v.command(ViewerCommand::OpenItem(index), cx),
                        )))
                        .child(
                            item("list-new-tab", "新しいタブで開く").on_click(cx.listener(
                                move |v, _, _, cx| {
                                    v.command(ViewerCommand::BackgroundItem(index), cx)
                                },
                            )),
                        )
                        .child(
                            item("list-explorer", "エクスプローラで開く").on_click(cx.listener(
                                move |v, _, _, cx| {
                                    v.command(ViewerCommand::OpenInExplorer(reveal.clone()), cx)
                                },
                            )),
                        )
                        .child(item("list-favorite", label).on_click(cx.listener(
                            move |v, _, _, cx| {
                                v.command(ViewerCommand::ToggleFavorite(favorite.clone()), cx)
                            },
                        ))),
                    )
                }
                MenuTarget::ListFile { index, path } => overlay.child(
                    menu.child(item("list-open", "開く").on_click(cx.listener(
                        move |v, _, _, cx| v.command(ViewerCommand::OpenItem(index), cx),
                    )))
                    .child(
                        item("list-new-tab", "新しいタブで開く").on_click(cx.listener(
                            move |v, _, _, cx| v.command(ViewerCommand::BackgroundItem(index), cx),
                        )),
                    )
                    .child(
                        item("list-explorer", "エクスプローラで表示").on_click(cx.listener(
                            move |v, _, _, cx| {
                                v.command(ViewerCommand::OpenInExplorer(path.clone()), cx)
                            },
                        )),
                    ),
                ),
                MenuTarget::Tab { index, path, file } => {
                    menu = menu.child(item("tab-close-menu", "閉じる").on_click(cx.listener(
                        move |v, _, _, cx| v.command(ViewerCommand::CloseTab(index), cx),
                    )));
                    if let Some(path) = path {
                        let label = if file {
                            "エクスプローラで表示"
                        } else {
                            "エクスプローラで開く"
                        };
                        menu = menu.child(item("tab-explorer", label).on_click(cx.listener(
                            move |v, _, _, cx| {
                                v.command(ViewerCommand::OpenInExplorer(path.clone()), cx)
                            },
                        )));
                    }
                    overlay.child(menu)
                }
            };
        }
        if viewing {
            if self.service.view_model().media_path().is_none() {
                menu = menu.child(submenu("表示モード", cx));
            }
            if let Some(path) = self.service.view_model().viewing_path().cloned() {
                menu = menu.child(item("reveal", "エクスプローラで表示").on_click(cx.listener(
                    move |v, _, _, cx| v.command(ViewerCommand::OpenInExplorer(path.clone()), cx),
                )));
            }
            if !fullscreen {
                menu = menu.child(
                    item("fullscreen", "全画面")
                        .child("F")
                        .on_click(cx.listener(|v, _, window, cx| {
                            v.menu = None;
                            v.submenu_open = false;
                            v.toggle_fullscreen(window, cx);
                        })),
                );
            }
            if fullscreen || self.service.view_model().can_navigate(Step::Back) {
                menu = menu.child(separator()).child(
                    item(
                        "close",
                        if fullscreen {
                            "全画面を解除"
                        } else {
                            "一覧に戻る"
                        },
                    )
                    .child("Esc")
                    .on_click(cx.listener(|v, _, window, cx| {
                        v.menu = None;
                        v.submenu_open = false;
                        v.escape(window, cx)
                    })),
                );
            }
        } else {
            let has_recent = self.service.view_model().recent().next().is_some();
            if has_recent {
                menu = panel_width(x, y, RECENT_MENU);
            }
            menu = menu.child(
                item("open", "フォルダを開く…")
                    .child("Ctrl+O")
                    .on_click(cx.listener(|v, _, _, cx| v.command(ViewerCommand::PickFolder, cx))),
            );
            if has_recent {
                menu = menu.child(submenu("最近のフォルダ", cx));
            }
        }
        overlay = overlay.child(
            menu.child(separator())
                .child(item("quit", "終了").on_click(|_, window, _| window.remove_window())),
        );
        if popup.main_menu && self.submenu_open {
            let recent: Vec<_> = self.service.view_model().recent().cloned().collect();
            if !recent.is_empty() {
                let right = (w - (x + RECENT_MENU)).max(0.);
                let (left, sub_w) = if right >= 180. {
                    (x + RECENT_MENU, right.min(640.))
                } else {
                    let sub_w = x.clamp(180., 640.);
                    ((x - sub_w).max(0.), sub_w)
                };
                let mut sub = panel_width(left, y + 36., sub_w);
                for (index, path) in recent.into_iter().enumerate() {
                    let open = path.clone();
                    sub = sub.child(recent_row(("recent", index), wrapped_path(&path)).on_click(
                        cx.listener(move |v, _, _, cx| {
                            v.command(ViewerCommand::OpenRecent(open.clone()), cx)
                        }),
                    ));
                }
                overlay = overlay.child(sub);
            }
        }
        if viewing && self.submenu_open {
            let sub_w = 220.;
            let mut sub = panel_width(
                if x + 180. + sub_w <= w {
                    x + 180.
                } else {
                    (x - sub_w).max(0.)
                },
                y,
                sub_w,
            );
            for (id, label, mode) in [
                ("single", "1枚表示", DisplayMode::Single),
                ("to-left", "見開き（右→左）", DisplayMode::ToLeft),
                ("to-right", "見開き（左→右）", DisplayMode::ToRight),
            ] {
                let mark = if self.service.view_model().display_mode() == mode {
                    "●"
                } else {
                    "○"
                };
                sub = sub.child(item(id, format!("{mark}  {label}")).on_click(cx.listener(
                    move |v, _, _, cx| v.command(ViewerCommand::SetDisplayMode(mode), cx),
                )));
            }
            overlay = overlay.child(sub);
        }
        overlay
    }
}
