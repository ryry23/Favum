mod service;
mod state;
mod tab;
mod tab_content;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TabKind {
    FavoritesList,
    Folder,
    Image,
    Document,
    Media,
}
pub(crate) use crate::application::settings::NavGroup;
pub(crate) use service::{ViewerCommand, ViewerService};
pub(crate) use state::ViewerState;

#[cfg(test)]
mod harness;
#[cfg(test)]
mod tests;
