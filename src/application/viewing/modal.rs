use super::ViewerCommand;

#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Modal {
    PickingFolder,
}

#[allow(dead_code)]
impl Modal {
    pub(crate) fn allows(self, command: &ViewerCommand) -> bool {
        match self {
            Self::PickingFolder => matches!(
                command,
                ViewerCommand::ToggleGroup(_)
                    | ViewerCommand::SetDisplayMode(_)
                    | ViewerCommand::SetThumbnailEdge(_)
                    | ViewerCommand::ToggleMute
                    | ViewerCommand::TogglePlayback
                    | ViewerCommand::SeekMedia(_)
                    | ViewerCommand::SetVolume(_)
                    | ViewerCommand::Seek(_)
                    | ViewerCommand::Next
                    | ViewerCommand::Previous
                    | ViewerCommand::MoveSelection(_)
                    | ViewerCommand::ShowList
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::settings::NavGroup;
    use std::path::PathBuf;

    #[test]
    fn picking_folder_modal_blocks_mutating_navigation_and_allows_view_controls() {
        let modal = Modal::PickingFolder;
        assert!(!modal.allows(&ViewerCommand::PickFolder));
        assert!(!modal.allows(&ViewerCommand::OpenRoot(PathBuf::from("r"))));
        assert!(!modal.allows(&ViewerCommand::OpenFolder(PathBuf::from("r/a"))));
        assert!(!modal.allows(&ViewerCommand::OpenInExplorer(PathBuf::from("r"))));
        assert!(!modal.allows(&ViewerCommand::OpenFavoritesIndex));
        assert!(!modal.allows(&ViewerCommand::SelectTab(0)));
        assert!(!modal.allows(&ViewerCommand::CloseTab(0)));
        assert!(modal.allows(&ViewerCommand::ToggleGroup(NavGroup::Favorites)));
        assert!(modal.allows(&ViewerCommand::SetThumbnailEdge(160)));
        assert!(modal.allows(&ViewerCommand::ShowList));
    }
}
