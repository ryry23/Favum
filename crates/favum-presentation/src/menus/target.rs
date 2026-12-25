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
}

impl MenuTarget {
    pub(super) fn reserve_height(&self) -> f32 {
        match self {
            Self::TreeFolder(_) => 108.,
            Self::Library(_) => 180.,
            Self::Bookmark(_) => 108.,
            Self::ListFolder { .. } => 140.,
            Self::ListFile { .. } => 108.,
            Self::ListExecutable { .. } => 84.,
            Self::Tab { path, .. } => {
                if path.is_some() {
                    84.
                } else {
                    48.
                }
            }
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
