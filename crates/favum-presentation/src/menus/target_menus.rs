use super::super::*;
use super::parts::*;
use super::target::MenuTarget;
use std::path::PathBuf;

pub(super) fn target_menu(
    service: &ViewerService,
    x: f32,
    y: f32,
    target: MenuTarget,
    cx: &mut Context<Viewer>,
) -> Div {
    let menu = panel(x, y);
    match target {
        MenuTarget::Tab { index, path, file } => tab_menu(
            menu,
            index,
            service.view_model().tab_count(),
            path,
            file,
            cx,
        ),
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
        MenuTarget::ListExecutable { path } => list_executable_menu(menu, path, cx),
        MenuTarget::BreadcrumbHidden(items) => breadcrumb_hidden_menu(menu, items, cx),
    }
}

pub(super) fn cmd_item(
    id: &'static str,
    label: &'static str,
    command: impl Fn() -> ViewerCommand + 'static,
    cx: &mut Context<Viewer>,
) -> Stateful<Div> {
    item(id, label).on_click(cx.listener(move |v, _, _, cx| v.command(command(), cx)))
}

fn explorer_item(
    id: &'static str,
    label: &'static str,
    path: PathBuf,
    cx: &mut Context<Viewer>,
) -> Stateful<Div> {
    cmd_item(
        id,
        label,
        move || ViewerCommand::OpenInExplorer(path.clone()),
        cx,
    )
}

fn bookmark_toggle_item(
    id: &'static str,
    path: PathBuf,
    bookmarked: bool,
    cx: &mut Context<Viewer>,
) -> Stateful<Div> {
    let label = bookmark_toggle_label(bookmarked);
    cmd_item(
        id,
        label,
        move || ViewerCommand::ToggleBookmark(path.clone()),
        cx,
    )
}

fn tab_menu(
    mut menu: Div,
    index: usize,
    tab_count: usize,
    path: Option<PathBuf>,
    file: bool,
    cx: &mut Context<Viewer>,
) -> Div {
    menu = menu.child(cmd_item(
        "tab-close-menu",
        text::CLOSE,
        move || ViewerCommand::CloseTab(index),
        cx,
    ));
    if tab_count > 1 {
        menu = menu.child(cmd_item(
            "tab-close-others",
            text::CLOSE_OTHER_TABS,
            move || ViewerCommand::CloseOtherTabs(index),
            cx,
        ));
    }
    if index + 1 < tab_count {
        menu = menu.child(cmd_item(
            "tab-close-right",
            text::CLOSE_TABS_TO_RIGHT,
            move || ViewerCommand::CloseTabsToRight(index),
            cx,
        ));
    }
    if let Some(path) = path {
        let label = if file {
            text::REVEAL_IN_EXPLORER
        } else {
            text::OPEN_IN_EXPLORER
        };
        menu = menu
            .child(separator())
            .child(explorer_item("tab-explorer", label, path, cx));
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
    let (open_bg, reveal, bookmark, remove) =
        (folder.clone(), folder.clone(), folder.clone(), folder);
    if is_open {
        menu = menu.child(cmd_item(
            "collapse",
            text::COLLAPSE,
            || ViewerCommand::CollapseTree,
            cx,
        ));
    }
    menu.child(cmd_item(
        "library-new-tab",
        text::OPEN_IN_NEW_TAB,
        move || ViewerCommand::BackgroundLibrary(open_bg.clone()),
        cx,
    ))
    .child(explorer_item(
        "library-explorer",
        text::OPEN_IN_EXPLORER,
        reveal,
        cx,
    ))
    .child(bookmark_toggle_item(
        "library-bookmark",
        bookmark,
        bookmarked,
        cx,
    ))
    .child(separator())
    .child(cmd_item(
        "unlist",
        text::REMOVE_FROM_LIBRARY,
        move || ViewerCommand::RemoveLibrary(remove.clone()),
        cx,
    ))
}

fn bookmark_menu(menu: Div, folder: PathBuf, cx: &mut Context<Viewer>) -> Div {
    let (open_bg, reveal, remove) = (folder.clone(), folder.clone(), folder);
    menu.child(cmd_item(
        "bookmark-new-tab",
        text::OPEN_IN_NEW_TAB,
        move || ViewerCommand::BackgroundBookmark(open_bg.clone()),
        cx,
    ))
    .child(explorer_item(
        "bookmark-explorer",
        text::OPEN_IN_EXPLORER,
        reveal,
        cx,
    ))
    .child(cmd_item(
        "unbookmark",
        text::BOOKMARK_REMOVE,
        move || ViewerCommand::RemoveBookmark(remove.clone()),
        cx,
    ))
}

fn tree_folder_menu(menu: Div, folder: PathBuf, bookmarked: bool, cx: &mut Context<Viewer>) -> Div {
    let (open_bg, path) = (folder.clone(), folder.clone());
    menu.child(cmd_item(
        "tree-new-tab",
        text::OPEN_IN_NEW_TAB,
        move || ViewerCommand::BackgroundFolder(open_bg.clone()),
        cx,
    ))
    .child(explorer_item(
        "explorer",
        text::OPEN_IN_EXPLORER,
        folder,
        cx,
    ))
    .child(bookmark_toggle_item(
        "bookmark-toggle",
        path,
        bookmarked,
        cx,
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
    menu.child(cmd_item(
        "list-open",
        text::OPEN,
        move || ViewerCommand::OpenItem(index),
        cx,
    ))
    .child(cmd_item(
        "list-new-tab",
        text::OPEN_IN_NEW_TAB,
        move || ViewerCommand::BackgroundItem(index),
        cx,
    ))
    .child(explorer_item(
        "list-explorer",
        text::OPEN_IN_EXPLORER,
        reveal,
        cx,
    ))
    .child(bookmark_toggle_item(
        "list-bookmark",
        bookmark,
        bookmarked,
        cx,
    ))
}

fn list_executable_menu(menu: Div, path: PathBuf, cx: &mut Context<Viewer>) -> Div {
    let launch = path.clone();
    menu.child(cmd_item(
        "list-launch",
        text::LAUNCH,
        move || ViewerCommand::LaunchExecutable(launch.clone()),
        cx,
    ))
    .child(explorer_item(
        "list-explorer",
        text::REVEAL_IN_EXPLORER,
        path,
        cx,
    ))
}

fn list_file_menu(menu: Div, index: usize, path: PathBuf, cx: &mut Context<Viewer>) -> Div {
    menu.child(cmd_item(
        "list-open",
        text::OPEN,
        move || ViewerCommand::OpenItem(index),
        cx,
    ))
    .child(cmd_item(
        "list-new-tab",
        text::OPEN_IN_NEW_TAB,
        move || ViewerCommand::BackgroundItem(index),
        cx,
    ))
    .child(explorer_item(
        "list-explorer",
        text::REVEAL_IN_EXPLORER,
        path,
        cx,
    ))
}

fn bookmark_toggle_label(bookmarked: bool) -> &'static str {
    if bookmarked {
        text::BOOKMARK_REMOVE
    } else {
        text::BOOKMARK_ADD
    }
}

fn breadcrumb_hidden_menu(
    menu: Div,
    items: Vec<(String, PathBuf)>,
    cx: &mut Context<Viewer>,
) -> Div {
    let mut sub = menu
        .id("breadcrumb-hidden-menu")
        .max_h(px(360.))
        .overflow_y_scroll();
    for (idx, (label, path)) in items.into_iter().enumerate() {
        let open_path = path.clone();
        let bg_path = path;
        sub = sub.child(
            item(("breadcrumb-hidden-item", idx), label)
                .on_mouse_down(
                    MouseButton::Middle,
                    cx.listener(move |v, _, _, cx| {
                        cx.stop_propagation();
                        v.command(ViewerCommand::BackgroundFolder(bg_path.clone()), cx);
                    }),
                )
                .on_click(cx.listener(move |v, _, _, cx| {
                    v.browser.update(cx, |b, _| b.set_reveal_tree(true));
                    v.command(ViewerCommand::OpenFolder(open_path.clone()), cx);
                })),
        );
    }
    div().child(sub)
}
