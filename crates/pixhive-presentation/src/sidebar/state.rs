use super::super::*;
use pixhive_application::viewing::NavGroup;
use std::path::PathBuf;

pub(crate) struct Sidebar {
    pub(super) hover_favorite: Option<(NavGroup, PathBuf)>,
    pub(super) width: f32,
    pub(super) resizing: bool,
}

impl Sidebar {
    pub(crate) fn width(&self) -> f32 {
        self.width
    }
    pub(crate) fn is_resizing(&self) -> bool {
        self.resizing
    }
    pub(crate) fn start_resizing(&mut self) {
        self.resizing = true;
    }
    pub(crate) fn stop_resizing(&mut self) {
        self.resizing = false;
    }
    pub(crate) fn drag_width(&mut self, x: f32, still_resizing: bool) -> bool {
        self.resizing = still_resizing;
        if still_resizing {
            self.width = x;
        }
        still_resizing
    }
}

impl Default for Sidebar {
    fn default() -> Self {
        Self {
            hover_favorite: None,
            width: 220.,
            resizing: false,
        }
    }
}

impl EventEmitter<ViewerCommand> for Sidebar {}

#[derive(Clone, Copy)]
pub(super) struct NavSpec {
    pub(super) star: bool,
    pub(super) group: NavGroup,
    pub(super) open_with: fn(PathBuf) -> ViewerCommand,
    pub(super) middle: fn(PathBuf) -> ViewerCommand,
    pub(super) menu: fn(PathBuf) -> menus::MenuTarget,
}

pub(super) fn nav_name_command(
    open_with: fn(PathBuf) -> ViewerCommand,
    path: PathBuf,
) -> ViewerCommand {
    open_with(path)
}

pub(super) fn nav_toggle_command(group: NavGroup, path: PathBuf) -> ViewerCommand {
    ViewerCommand::ToggleBranch { group, path }
}

pub(super) struct FullPathTip(pub(super) String);

impl Render for FullPathTip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .px_2()
            .py_1()
            .rounded(px(4.))
            .bg(rgb(theme::BG_TOOLTIP))
            .border_1()
            .border_color(rgb(theme::BORDER_TOOLTIP))
            .text_size(px(12.))
            .text_color(rgb(theme::TEXT_PRIMARY))
            .child(self.0.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::{nav_name_command, nav_toggle_command};
    use pixhive_application::viewing::{NavGroup, ViewerCommand};
    use std::path::PathBuf;

    #[test]
    fn nav_name_click_opens_without_toggling() {
        let path = PathBuf::from("photos");
        assert_eq!(
            nav_name_command(ViewerCommand::OpenOpened, path.clone()),
            ViewerCommand::OpenOpened(path.clone())
        );
        assert_eq!(
            nav_name_command(ViewerCommand::OpenFavorite, path.clone()),
            ViewerCommand::OpenFavorite(path.clone())
        );
        assert_eq!(
            nav_toggle_command(NavGroup::Opened, path.clone()),
            ViewerCommand::ToggleBranch {
                group: NavGroup::Opened,
                path
            }
        );
    }
}
