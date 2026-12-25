use super::super::*;
use std::path::PathBuf;

#[derive(Clone)]
pub(crate) enum MenuTarget {
    TreeFolder(PathBuf),
    ListFolder {
        index: usize,
        path: PathBuf,
    },
    ListFile {
        index: usize,
        path: PathBuf,
    },
    ListExecutable {
        path: PathBuf,
    },
    Library(PathBuf),
    Bookmark(PathBuf),
    Tab {
        index: usize,
        path: Option<PathBuf>,
        file: bool,
    },
    BreadcrumbHidden(Vec<(String, PathBuf)>),
}

const MENU_PAD_Y: f32 = 12.;
const MENU_ROW_H: f32 = 32.;
const MENU_SEP_H: f32 = 8.;

const fn menu_height(rows: usize, seps: usize) -> f32 {
    MENU_PAD_Y + rows as f32 * MENU_ROW_H + seps as f32 * MENU_SEP_H
}

impl MenuTarget {
    pub(super) fn reserve_height(&self) -> f32 {
        match self {
            Self::TreeFolder(_) => menu_height(3, 0),
            Self::Library(_) => menu_height(5, 1),
            Self::Bookmark(_) => menu_height(3, 0),
            Self::ListFolder { .. } => menu_height(4, 0),
            Self::ListFile { .. } => menu_height(3, 0),
            Self::ListExecutable { .. } => menu_height(2, 1),
            Self::Tab { path, .. } => {
                if path.is_some() {
                    menu_height(4, 1)
                } else {
                    menu_height(3, 0) + 4.
                }
            }
            Self::BreadcrumbHidden(items) => menu_height(items.len(), 0).min(360.),
        }
    }
}

pub(crate) struct Popup {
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
    pub fn breadcrumb_hidden(position: Point<Pixels>, items: Vec<(String, PathBuf)>) -> Self {
        Self {
            main_menu: false,
            position,
            target: Some(MenuTarget::BreadcrumbHidden(items)),
        }
    }
    pub fn list_executable(position: Point<Pixels>, path: PathBuf) -> Self {
        Self {
            main_menu: false,
            position,
            target: Some(MenuTarget::ListExecutable { path }),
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
