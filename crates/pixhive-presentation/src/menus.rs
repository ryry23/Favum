// コンテキストメニューとメインメニューの項目定義・位置決め・表示を1か所で管理している。
// ターゲットごとに関数は分離済みで、単一の責務のためファイルは分割しない。
use super::*;
use pixhive_application::viewing::NavGroup;
use std::path::PathBuf;

#[derive(Clone)]
pub(super) enum MenuTarget {
    TreeFolder(PathBuf),
    ListFolder {
        index: usize,
        path: PathBuf,
    },
    ListFile {
        index: usize,
        path: PathBuf,
    },
    Registered(PathBuf),
    Favorite(PathBuf),
    Tab {
        index: usize,
        path: Option<PathBuf>,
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
    pub fn tab(position: Point<Pixels>, index: usize, path: Option<PathBuf>, file: bool) -> Self {
        Self {
            main_menu: false,
            position,
            target: Some(MenuTarget::Tab { index, path, file }),
        }
    }
    pub fn list(position: Point<Pixels>, index: usize, path: PathBuf, file: bool) -> Self {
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

const RECENT_MENU: f32 = 208.;

fn submenu(label: &'static str, cx: &mut Context<Viewer>) -> Stateful<Div> {
    item("submenu", label)
        .child("▶")
        .on_hover(cx.listener(|v, over: &bool, _, cx| {
            if *over && !v.submenu_open {
                v.submenu_open = true;
                v.resize_submenu_open = false;
                cx.notify();
            }
        }))
        .on_click(cx.listener(|v, _, _, cx| {
            v.submenu_open = true;
            v.resize_submenu_open = false;
            cx.notify();
        }))
}

fn separator() -> Div {
    div().h(px(1.)).bg(rgb(theme::BG_MENU_SEPARATOR))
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
        .hover(|d| d.bg(rgb(theme::BG_NAV_ACTIVE)))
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
        .hover(|d| d.bg(rgb(theme::BG_NAV_ACTIVE)))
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
        .bg(rgb(theme::BG_MENU))
        .bg(rgb(theme::BG_MENU_SUB))
        .rounded_md()
        .text_size(px(13.))
        .border_1()
        .border_color(rgb(theme::BORDER_MENU))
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
        let overlay = div()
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
        if let Some(target) = popup.target.clone() {
            let menu = match target {
                MenuTarget::Tab { index, path, file } => self.tab_menu(x, y, index, path, file, cx),
                other => self.list_menu(x, y, other, cx),
            };
            return overlay.child(menu);
        }
        self.main_menu(overlay, x, y, w, popup.main_menu, viewing, fullscreen, cx)
    }

    fn tab_menu(
        &self,
        x: f32,
        y: f32,
        index: usize,
        path: Option<PathBuf>,
        file: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut menu = panel(x, y).child(item("tab-close-menu", "閉じる").on_click(
            cx.listener(move |v, _, _, cx| v.command(ViewerCommand::CloseTab(index), cx)),
        ));
        if let Some(path) = path {
            let label = if file {
                "エクスプローラで表示"
            } else {
                "エクスプローラで開く"
            };
            menu = menu.child(item("tab-explorer", label).on_click(cx.listener(
                move |v, _, _, cx| v.command(ViewerCommand::OpenInExplorer(path.clone()), cx),
            )));
        }
        menu
    }

    #[expect(
        clippy::too_many_lines,
        reason = "MenuTarget を振り分けて項目を並べるだけの単一 match である"
    )]
    fn list_menu(&self, x: f32, y: f32, target: MenuTarget, cx: &mut Context<Self>) -> Div {
        let mut menu = panel(x, y);
        match target {
            MenuTarget::Registered(folder) => {
                let (open_bg, reveal, remove) = (folder.clone(), folder.clone(), folder.clone());
                if self.service.view_model().tree_open() == Some(&folder) {
                    menu = menu.child(item("collapse", "折りたたむ").on_click(cx.listener(
                        |v, _, _, cx| v.command(ViewerCommand::CollapseTree(NavGroup::Opened), cx),
                    )));
                }
                menu.child(
                    item("registered-new-tab", "新しいタブで開く").on_click(cx.listener(
                        move |v, _, _, cx| {
                            v.command(ViewerCommand::BackgroundOpened(open_bg.clone()), cx)
                        },
                    )),
                )
                .child(
                    item("registered-explorer", "エクスプローラで開く").on_click(cx.listener(
                        move |v, _, _, cx| {
                            v.command(ViewerCommand::OpenInExplorer(reveal.clone()), cx)
                        },
                    )),
                )
                .child(separator())
                .child(
                    item("unlist", "一覧から外す").on_click(cx.listener(move |v, _, _, cx| {
                        v.command(ViewerCommand::RemoveOpened(remove.clone()), cx)
                    })),
                )
            }
            MenuTarget::Favorite(folder) => {
                let (open_bg, reveal, remove) = (folder.clone(), folder.clone(), folder.clone());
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
                menu.child(
                    item("favorite-new-tab", "新しいタブで開く").on_click(cx.listener(
                        move |v, _, _, cx| {
                            v.command(ViewerCommand::BackgroundFavorite(open_bg.clone()), cx)
                        },
                    )),
                )
                .child(
                    item("favorite-explorer", "エクスプローラで開く").on_click(cx.listener(
                        move |v, _, _, cx| {
                            v.command(ViewerCommand::OpenInExplorer(reveal.clone()), cx)
                        },
                    )),
                )
                .child(
                    item("unfavorite", "お気に入りから外す").on_click(cx.listener(
                        move |v, _, _, cx| {
                            v.command(ViewerCommand::RemoveFavorite(remove.clone()), cx)
                        },
                    )),
                )
            }
            MenuTarget::TreeFolder(folder) => {
                let (open_bg, path) = (folder.clone(), folder.clone());
                let label = self.favorite_toggle_label(&path);
                menu.child(
                    item("tree-new-tab", "新しいタブで開く").on_click(cx.listener(
                        move |v, _, _, cx| {
                            v.command(ViewerCommand::BackgroundFolder(open_bg.clone()), cx)
                        },
                    )),
                )
                .child(
                    item("favorite-toggle", label).on_click(cx.listener(move |v, _, _, cx| {
                        v.command(ViewerCommand::ToggleFavorite(path.clone()), cx)
                    })),
                )
                .child(
                    item("explorer", "エクスプローラで開く").on_click(cx.listener(
                        move |v, _, _, cx| {
                            v.command(ViewerCommand::OpenInExplorer(folder.clone()), cx)
                        },
                    )),
                )
            }
            MenuTarget::ListFolder { index, path } => {
                let (reveal, favorite) = (path.clone(), path);
                let label = self.favorite_toggle_label(&favorite);
                menu.child(item("list-open", "開く").on_click(
                    cx.listener(move |v, _, _, cx| v.command(ViewerCommand::OpenItem(index), cx)),
                ))
                .child(
                    item("list-new-tab", "新しいタブで開く").on_click(cx.listener(
                        move |v, _, _, cx| v.command(ViewerCommand::BackgroundItem(index), cx),
                    )),
                )
                .child(
                    item("list-explorer", "エクスプローラで開く").on_click(cx.listener(
                        move |v, _, _, cx| {
                            v.command(ViewerCommand::OpenInExplorer(reveal.clone()), cx)
                        },
                    )),
                )
                .child(
                    item("list-favorite", label).on_click(cx.listener(move |v, _, _, cx| {
                        v.command(ViewerCommand::ToggleFavorite(favorite.clone()), cx)
                    })),
                )
            }
            MenuTarget::ListFile { index, path } => menu
                .child(item("list-open", "開く").on_click(
                    cx.listener(move |v, _, _, cx| v.command(ViewerCommand::OpenItem(index), cx)),
                ))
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
            MenuTarget::Tab { .. } => unreachable!("tab menu is handled separately"),
        }
    }

    fn favorite_toggle_label(&self, path: &std::path::Path) -> &'static str {
        if self.service.view_model().favorites().any(|p| p == path) {
            "お気に入りから外す"
        } else {
            "お気に入りに追加"
        }
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "main_menu の描画に必要な座標と状態を受け取る"
    )]
    fn main_menu(
        &self,
        mut overlay: Div,
        x: f32,
        y: f32,
        w: f32,
        is_main: bool,
        viewing: bool,
        fullscreen: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut menu = panel(x, y);
        if viewing {
            if self.service.view_model().media_path().is_none() {
                menu = menu.child(submenu("表示モード", cx)).child(
                    item("resize-submenu", "縮小フィルタ")
                        .child("▶")
                        .on_hover(cx.listener(|v, over: &bool, _, cx| {
                            if *over && !v.resize_submenu_open {
                                v.resize_submenu_open = true;
                                v.submenu_open = false;
                                cx.notify();
                            }
                        }))
                        .on_click(cx.listener(|v, _, _, cx| {
                            v.resize_submenu_open = true;
                            v.submenu_open = false;
                            cx.notify();
                        })),
                );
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
                            v.resize_submenu_open = false;
                            v.toggle_fullscreen(window, cx);
                        })),
                );
            }
            if fullscreen || self.service.view_model().can_navigate(Step::Back) {
                let label = if fullscreen {
                    "全画面を解除"
                } else {
                    "一覧に戻る"
                };
                menu = menu
                    .child(separator())
                    .child(item("close", label).child("Esc").on_click(cx.listener(
                        |v, _, window, cx| {
                            v.menu = None;
                            v.submenu_open = false;
                            v.resize_submenu_open = false;
                            v.escape(window, cx)
                        },
                    )));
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
        if is_main
            && self.submenu_open
            && let Some(sub) = self.recent_submenu(x, y, w, cx)
        {
            overlay = overlay.child(sub);
        }
        if viewing && self.submenu_open {
            overlay = overlay.child(self.display_mode_submenu(x, y, w, cx));
        }
        if viewing && self.resize_submenu_open {
            overlay = overlay.child(self.resize_filter_submenu(x, y, w, cx));
        }
        overlay
    }

    fn recent_submenu(&self, x: f32, y: f32, w: f32, cx: &mut Context<Self>) -> Option<Div> {
        let recent: Vec<_> = self.service.view_model().recent().cloned().collect();
        if recent.is_empty() {
            return None;
        }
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
        Some(sub)
    }

    fn display_mode_submenu(&self, x: f32, y: f32, w: f32, cx: &mut Context<Self>) -> Div {
        let sub_w = 220.;
        let left = if x + 180. + sub_w <= w {
            x + 180.
        } else {
            (x - sub_w).max(0.)
        };
        let mut sub = panel_width(left, y, sub_w);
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
            sub = sub.child(item(id, format!("{mark}  {label}")).on_click(
                cx.listener(move |v, _, _, cx| v.command(ViewerCommand::SetDisplayMode(mode), cx)),
            ));
        }
        let spread_cover = self.service.view_model().spread_cover();
        let check = if spread_cover { "✓" } else { " " };
        sub = sub.child(separator()).child(
            item("spread-cover", format!("{check}  表紙を単独表示")).on_click(cx.listener(
                move |v, _, _, cx| v.command(ViewerCommand::SetSpreadCover(!spread_cover), cx),
            )),
        );
        sub
    }

    fn resize_filter_submenu(&self, x: f32, y: f32, w: f32, cx: &mut Context<Self>) -> Div {
        use pixhive_application::loading::ResizeFilter;
        let sub_w = 260.;
        let left = if x + 180. + sub_w <= w {
            x + 180.
        } else {
            (x - sub_w).max(0.)
        };
        let mut sub = panel_width(left, y + 28., sub_w);
        let current = self.display_resize;
        for (id, label, filter) in [
            ("resize-standard", "標準", ResizeFilter::Standard),
            ("resize-soft", "ソフト", ResizeFilter::Soft),
            ("resize-sharp", "シャープ", ResizeFilter::Sharp),
        ] {
            let mark = if current.filter == filter {
                "●"
            } else {
                "○"
            };
            sub = sub.child(item(id, format!("{mark}  {label}")).on_click(cx.listener(
                move |v, _, _, cx| {
                    v.display_resize.filter = filter;
                    v.apply_display_resize(cx);
                },
            )));
        }
        let linear_check = if current.linear_rgb { "✓" } else { " " };
        let sharpen_check = if current.sharpen { "✓" } else { " " };
        sub = sub
            .child(separator())
            .child(
                item(
                    "resize-linear",
                    format!("{linear_check}  ガンマ補正あり（Linear RGB）"),
                )
                .on_click(cx.listener(|v, _, _, cx| {
                    v.display_resize.linear_rgb = !v.display_resize.linear_rgb;
                    v.apply_display_resize(cx);
                })),
            )
            .child(
                item(
                    "resize-sharpen",
                    format!("{sharpen_check}  軽いシャープネス"),
                )
                .on_click(cx.listener(|v, _, _, cx| {
                    v.display_resize.sharpen = !v.display_resize.sharpen;
                    v.apply_display_resize(cx);
                })),
            );
        sub
    }
}

impl Viewer {
    fn apply_display_resize(&mut self, cx: &mut Context<Self>) {
        self.service.set_display_resize(self.display_resize);
        self.image_cache
            .update(cx, |c, _| *c = ImageCache::default());
        self.menu = None;
        self.submenu_open = false;
        self.resize_submenu_open = false;
        cx.notify();
    }
}
