use crate::application::{
    settings::NavGroup,
    viewing::{TabKind, ViewerService},
};
use crate::domain::viewing::DisplayMode;
use std::path::PathBuf;

#[allow(dead_code)]
pub(crate) struct ViewModel<'a> {
    service: &'a ViewerService,
}

#[allow(dead_code)]
impl<'a> ViewModel<'a> {
    pub(crate) fn new(service: &'a ViewerService) -> Self {
        Self { service }
    }

    pub(crate) fn tab_count(&self) -> usize {
        self.service.tab_count()
    }

    pub(crate) fn tab_kind(&self, index: usize) -> TabKind {
        self.service.tab_kind(index)
    }

    pub(crate) fn tab_folder(&self, index: usize) -> Option<&'a PathBuf> {
        self.service.tab_folder(index)
    }

    pub(crate) fn tab_progress(&self, index: usize) -> Option<(usize, usize)> {
        self.service.tab_progress(index)
    }

    pub(crate) fn display_mode(&self) -> DisplayMode {
        self.service.display_mode()
    }

    pub(crate) fn thumbnail_edge(&self) -> u32 {
        self.service.thumbnail_edge()
    }

    pub(crate) fn group_open(&self, group: NavGroup) -> bool {
        self.service.group_open(group)
    }

    pub(crate) fn error(&self) -> Option<&'a str> {
        self.service.error()
    }

    pub(crate) fn is_picking(&self) -> bool {
        self.service.is_picking()
    }
}
