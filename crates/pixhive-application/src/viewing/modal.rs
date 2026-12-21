use super::ViewerCommand;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Modal {
    PickingFolder,
}

impl Modal {
    pub fn allows(self, _command: &ViewerCommand) -> bool {
        match self {
            Self::PickingFolder => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::NavGroup;
    use std::path::PathBuf;

    #[test]
    fn picking_folder_modal_blocks_all_commands() {
        let modal = Modal::PickingFolder;
        assert!(!modal.allows(&ViewerCommand::PickFolder));
        assert!(!modal.allows(&ViewerCommand::OpenRoot(PathBuf::from("r"))));
        assert!(!modal.allows(&ViewerCommand::OpenFolder(PathBuf::from("r/a"))));
        assert!(!modal.allows(&ViewerCommand::OpenInExplorer(PathBuf::from("r"))));
        assert!(!modal.allows(&ViewerCommand::OpenFavoritesIndex));
        assert!(!modal.allows(&ViewerCommand::SelectTab(0)));
        assert!(!modal.allows(&ViewerCommand::CloseTab(0)));
        assert!(!modal.allows(&ViewerCommand::ToggleGroup(NavGroup::Favorites)));
        assert!(!modal.allows(&ViewerCommand::CollapseTree(NavGroup::Favorites)));
        assert!(!modal.allows(&ViewerCommand::SetThumbnailEdge(160)));
        assert!(!modal.allows(&ViewerCommand::ShowList));
        assert!(!modal.allows(&ViewerCommand::Next));
        assert!(!modal.allows(&ViewerCommand::Previous));
        assert!(!modal.allows(&ViewerCommand::MoveSelection(1)));
        assert!(!modal.allows(&ViewerCommand::Seek(0)));
        assert!(!modal.allows(&ViewerCommand::TogglePlayback));
        assert!(!modal.allows(&ViewerCommand::ToggleMute));
        assert!(!modal.allows(&ViewerCommand::SeekMedia(0.5)));
        assert!(!modal.allows(&ViewerCommand::SetVolume(0.5)));
    }
}
