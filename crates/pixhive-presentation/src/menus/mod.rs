mod parts;
mod target;

use super::*;
use parts::{
    RECENT_MENU, item, panel, panel_width, recent_row, separator, sibling_item, submenu,
    wrapped_path,
};
use std::path::PathBuf;
pub(crate) use target::{MenuTarget, Popup};

pub(super) fn popup(
    service: &ViewerService,
    submenu_open: bool,
    popup: &Popup,
    w: f32,
    h: f32,
    fullscreen: bool,
    cx: &mut Context<Viewer>,
) -> Div {
    let pos = popup.position;
    let viewing =
        !popup.main_menu && popup.target.is_none() && service.view_model().state().viewing;
    let reserve = match &popup.target {
        Some(target) => target.reserve_height(),
        None if popup.main_menu => 112.,
        None if viewing => 188.,
        None => 80.,
    };
    let width = if viewing {
        360.
    } else if popup.main_menu && submenu_open {
        180. + RECENT_MENU + 4.
    } else {
        182.
    };
    let x = f32::from(pos.x).min((w - width).max(0.));
    let y = f32::from(pos.y).min((h - reserve).max(0.));
    let overlay = div()
        .absolute()
        .inset_0()
        .text_sm()
        .on_mouse_down(
            MouseButton::Middle,
            cx.listener(|v, _, window, cx| {
                if v.service.view_model().state().viewing && !v.service.view_model().is_picking() {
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
        return overlay.child(target_menu(service, x, y, target, cx));
    }
    let menu_ctx = MainMenuContext {
        x,
        y,
        w,
        is_main: popup.main_menu,
        viewing,
        fullscreen,
        submenu_open,
    };
    main_menu(service, overlay, menu_ctx, cx)
}

fn target_menu(
    service: &ViewerService,
    x: f32,
    y: f32,
    target: MenuTarget,
    cx: &mut Context<Viewer>,
) -> Div {
    let menu = panel(x, y);
    match target {
        MenuTarget::Tab { index, path, file } => tab_menu(menu, index, path, file, cx),
        MenuTarget::Library(folder) => {
            let is_open = service.view_model().tree_open() == Some(&folder);
            let bookmarked = service.view_model().is_bookmarked(&folder);
            library_menu(menu, folder, is_open, bookmarked, cx)
        }
        MenuTarget::Bookmark(folder) => bookmark_menu(menu, folder, cx),
        MenuTarget::TreeFolder(folder) => {
            let bookmarked = service.view_model().is_bookmarked(&folder);
            tree_folder_menu(menu, folder, bookmarked, cx)
        }
        MenuTarget::ListFolder { index, path } => {
            let bookmarked = service.view_model().is_bookmarked(&path);
            list_folder_menu(menu, index, path, bookmarked, cx)
        }
        MenuTarget::ListFile { index, path } => list_file_menu(menu, index, path, cx),
    }
}

fn tab_menu(
    mut menu: Div,
    index: usize,
    path: Option<PathBuf>,
    file: bool,
    cx: &mut Context<Viewer>,
) -> Div {
    menu =
        menu.child(item("tab-close-menu", "閉じる").on_click(
            cx.listener(move |v, _, _, cx| v.command(ViewerCommand::CloseTab(index), cx)),
        ));
    if let Some(path) = path {
        let label = if file {
            "エクスプローラで表示"
        } else {
            "エクスプローラで開く"
        };
        menu = menu.child(
            item("tab-explorer", label).on_click(cx.listener(move |v, _, _, cx| {
                v.command(ViewerCommand::OpenInExplorer(path.clone()), cx)
            })),
        );
    }
    menu
}

fn library_menu(
    mut menu: Div,
    folder: PathBuf,
    is_open: bool,
    bookmarked: bool,
    cx: &mut Context<Viewer>,
) -> Div {
    let (open_bg, reveal, bookmark, remove) = (
        folder.clone(),
        folder.clone(),
        folder.clone(),
        folder.clone(),
    );
    let label = bookmark_toggle_label(bookmarked);
    if is_open {
        menu = menu.child(
            item("collapse", "折りたたむ")
                .on_click(cx.listener(|v, _, _, cx| v.command(ViewerCommand::CollapseTree, cx))),
        );
    }
    menu.child(
        item("library-new-tab", "新しいタブで開く").on_click(cx.listener(move |v, _, _, cx| {
            v.command(ViewerCommand::BackgroundLibrary(open_bg.clone()), cx)
        })),
    )
    .child(item("library-explorer", "エクスプローラで開く").on_click(
        cx.listener(move |v, _, _, cx| {
            v.command(ViewerCommand::OpenInExplorer(reveal.clone()), cx)
        }),
    ))
    .child(
        item("library-bookmark", label).on_click(cx.listener(move |v, _, _, cx| {
            v.command(ViewerCommand::ToggleBookmark(bookmark.clone()), cx)
        })),
    )
    .child(separator())
    .child(item("unlist", "一覧から外す").on_click(
        cx.listener(move |v, _, _, cx| v.command(ViewerCommand::RemoveLibrary(remove.clone()), cx)),
    ))
}

fn bookmark_menu(menu: Div, folder: PathBuf, cx: &mut Context<Viewer>) -> Div {
    let (open_bg, reveal, remove) = (folder.clone(), folder.clone(), folder);
    menu.child(
        item("bookmark-new-tab", "新しいタブで開く").on_click(cx.listener(move |v, _, _, cx| {
            v.command(ViewerCommand::BackgroundBookmark(open_bg.clone()), cx)
        })),
    )
    .child(item("bookmark-explorer", "エクスプローラで開く").on_click(
        cx.listener(move |v, _, _, cx| {
            v.command(ViewerCommand::OpenInExplorer(reveal.clone()), cx)
        }),
    ))
    .child(item("unbookmark", "ブックマークから外す").on_click(
        cx.listener(move |v, _, _, cx| {
            v.command(ViewerCommand::RemoveBookmark(remove.clone()), cx)
        }),
    ))
}

fn tree_folder_menu(menu: Div, folder: PathBuf, bookmarked: bool, cx: &mut Context<Viewer>) -> Div {
    let (open_bg, path) = (folder.clone(), folder.clone());
    let label = bookmark_toggle_label(bookmarked);
    menu.child(
        item("tree-new-tab", "新しいタブで開く").on_click(cx.listener(move |v, _, _, cx| {
            v.command(ViewerCommand::BackgroundFolder(open_bg.clone()), cx)
        })),
    )
    .child(item("bookmark-toggle", label).on_click(
        cx.listener(move |v, _, _, cx| v.command(ViewerCommand::ToggleBookmark(path.clone()), cx)),
    ))
    .child(item("explorer", "エクスプローラで開く").on_click(
        cx.listener(move |v, _, _, cx| {
            v.command(ViewerCommand::OpenInExplorer(folder.clone()), cx)
        }),
    ))
}

fn list_folder_menu(
    menu: Div,
    index: usize,
    path: PathBuf,
    bookmarked: bool,
    cx: &mut Context<Viewer>,
) -> Div {
    let (reveal, bookmark) = (path.clone(), path);
    let label = bookmark_toggle_label(bookmarked);
    menu.child(
        item("list-open", "開く").on_click(
            cx.listener(move |v, _, _, cx| v.command(ViewerCommand::OpenItem(index), cx)),
        ),
    )
    .child(item("list-new-tab", "新しいタブで開く").on_click(
        cx.listener(move |v, _, _, cx| v.command(ViewerCommand::BackgroundItem(index), cx)),
    ))
    .child(item("list-explorer", "エクスプローラで開く").on_click(
        cx.listener(move |v, _, _, cx| {
            v.command(ViewerCommand::OpenInExplorer(reveal.clone()), cx)
        }),
    ))
    .child(
        item("list-bookmark", label).on_click(cx.listener(move |v, _, _, cx| {
            v.command(ViewerCommand::ToggleBookmark(bookmark.clone()), cx)
        })),
    )
}

fn list_file_menu(menu: Div, index: usize, path: PathBuf, cx: &mut Context<Viewer>) -> Div {
    menu.child(
        item("list-open", "開く").on_click(
            cx.listener(move |v, _, _, cx| v.command(ViewerCommand::OpenItem(index), cx)),
        ),
    )
    .child(item("list-new-tab", "新しいタブで開く").on_click(
        cx.listener(move |v, _, _, cx| v.command(ViewerCommand::BackgroundItem(index), cx)),
    ))
    .child(item("list-explorer", "エクスプローラで表示").on_click(
        cx.listener(move |v, _, _, cx| v.command(ViewerCommand::OpenInExplorer(path.clone()), cx)),
    ))
}

fn bookmark_toggle_label(bookmarked: bool) -> &'static str {
    if bookmarked {
        "ブックマークから外す"
    } else {
        "ブックマークに追加"
    }
}

struct MainMenuContext {
    x: f32,
    y: f32,
    w: f32,
    is_main: bool,
    viewing: bool,
    fullscreen: bool,
    submenu_open: bool,
}

fn main_menu(
    service: &ViewerService,
    mut overlay: Div,
    ctx: MainMenuContext,
    cx: &mut Context<Viewer>,
) -> Div {
    let MainMenuContext {
        x,
        y,
        w,
        is_main,
        viewing,
        fullscreen,
        submenu_open,
    } = ctx;
    let mut menu = panel(x, y);
    if viewing {
        if service.view_model().media_path().is_none() {
            menu = menu.child(submenu("表示モード", cx));
        }
        if let Some(path) = service.view_model().viewing_path().cloned() {
            menu = menu.child(sibling_item("reveal", "エクスプローラで表示", cx).on_click(
                cx.listener(move |v, _, _, cx| {
                    v.command(ViewerCommand::OpenInExplorer(path.clone()), cx)
                }),
            ));
        }
        if !fullscreen {
            menu = menu.child(
                sibling_item("fullscreen", "全画面", cx)
                    .child(shortcut_hint("F"))
                    .on_click(cx.listener(|v, _, window, cx| {
                        v.menu = None;
                        v.submenu_open = false;
                        v.toggle_fullscreen(window, cx);
                    })),
            );
        }
        if fullscreen || service.view_model().can_navigate(Step::Back) {
            let label = if fullscreen {
                "全画面を解除"
            } else {
                "一覧に戻る"
            };
            menu = menu.child(separator()).child(
                sibling_item("close", label, cx)
                    .child(shortcut_hint("Esc"))
                    .on_click(cx.listener(|v, _, window, cx| {
                        v.menu = None;
                        v.submenu_open = false;
                        v.escape(window, cx)
                    })),
            );
        }
    } else {
        let has_recent = service.view_model().recent().next().is_some();
        if has_recent {
            menu = panel_width(x, y, RECENT_MENU);
        }
        menu = menu.child(
            sibling_item("open", "フォルダを開く…", cx)
                .child(shortcut_hint("Ctrl+O"))
                .on_click(cx.listener(|v, _, _, cx| v.command(ViewerCommand::PickFolder, cx))),
        );
        if has_recent {
            menu = menu.child(submenu("最近のフォルダ", cx));
        }
    }
    overlay =
        overlay.child(menu.child(separator()).child(
            sibling_item("quit", "終了", cx).on_click(|_, window, _| window.remove_window()),
        ));
    if is_main && submenu_open {
        let recent: Vec<_> = service.view_model().recent().cloned().collect();
        if let Some(sub) = recent_submenu(recent, x, y, w, cx) {
            overlay = overlay.child(sub);
        }
    }
    if viewing && submenu_open {
        overlay = overlay.child(display_mode_submenu(
            DisplayModeMenuProps {
                current: service.view_model().display_mode(),
                spread_cover: service.view_model().spread_cover(),
                x,
                y,
                w,
            },
            cx,
        ));
    }
    overlay
}

fn recent_submenu(
    recent: Vec<PathBuf>,
    x: f32,
    y: f32,
    w: f32,
    cx: &mut Context<Viewer>,
) -> Option<Div> {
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
            cx.listener(move |v, _, _, cx| v.command(ViewerCommand::OpenRecent(open.clone()), cx)),
        ));
    }
    Some(sub)
}

struct DisplayModeMenuProps {
    current: DisplayMode,
    spread_cover: bool,
    x: f32,
    y: f32,
    w: f32,
}

fn shortcut_hint(label: &'static str) -> Div {
    div()
        .pl_4()
        .text_xs()
        .text_color(rgb(theme::text_muted()))
        .child(label)
}

fn check_row(id: &'static str, mark: &'static str, label: &'static str) -> Stateful<Div> {
    item(id, "").child(
        div()
            .flex_1()
            .flex()
            .items_center()
            .child(
                div()
                    .w(px(18.))
                    .flex_none()
                    .text_color(rgb(theme::sand()))
                    .child(mark),
            )
            .child(label),
    )
}

fn display_mode_submenu(props: DisplayModeMenuProps, cx: &mut Context<Viewer>) -> Div {
    let DisplayModeMenuProps {
        current,
        spread_cover,
        x,
        y,
        w,
    } = props;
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
        let mark = if current == mode { "●" } else { "○" };
        sub = sub.child(check_row(id, mark, label).on_click(
            cx.listener(move |v, _, _, cx| v.command(ViewerCommand::SetDisplayMode(mode), cx)),
        ));
    }
    let check = if spread_cover { "✓" } else { "" };
    sub =
        sub.child(separator())
            .child(
                check_row("spread-cover", check, "表紙を単独表示").on_click(cx.listener(
                    move |v, _, _, cx| v.command(ViewerCommand::SetSpreadCover(!spread_cover), cx),
                )),
            );
    sub
}
