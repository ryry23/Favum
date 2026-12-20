mod background_tabs;
mod modal;
mod model;
mod restore;
mod service;
mod state;
mod tab;
mod tab_content;
mod tabs;
mod visit;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabKind {
    FavoritesList,
    Folder,
    Image,
    Document,
    Media,
}
pub use crate::settings::NavGroup;
pub use service::{ViewerCommand, ViewerService};
pub use state::ViewerState;

#[cfg(test)]
mod harness;
#[cfg(test)]
mod tests;
