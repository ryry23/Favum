mod background_tabs;
mod library;
mod media;
mod modal;
mod model;
mod preview;
mod queries;
mod restore;
mod service;
mod state;
mod tab;
mod tab_content;
mod tabs;
mod tree;
mod update;
mod visit;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabKind {
    Home,
    FavoritesList,
    OpenedList,
    Folder,
    Image,
    Document,
    Media,
}
pub use crate::settings::NavGroup;
pub use service::{ViewerCommand, ViewerService};
pub use state::ViewerState;

#[cfg(test)]
mod bench;
#[cfg(test)]
mod harness;
#[cfg(test)]
mod tests;
