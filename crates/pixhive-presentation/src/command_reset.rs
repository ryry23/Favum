use pixhive_application::viewing::ViewerCommand;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Reset {
    pub seek: bool,
    pub volume: bool,
    pub tab_hover: bool,
}

pub(super) fn reset_for(command: &ViewerCommand) -> Reset {
    let seek = !matches!(
        command,
        ViewerCommand::Seek(_)
            | ViewerCommand::SeekMedia(_)
            | ViewerCommand::SetVolume(_)
            | ViewerCommand::ToggleMute
            | ViewerCommand::TogglePlayback
    );
    let volume = !matches!(
        command,
        ViewerCommand::SetVolume(_) | ViewerCommand::ToggleMute | ViewerCommand::TogglePlayback
    );
    let tab_hover = matches!(
        command,
        ViewerCommand::MoveTab(..)
            | ViewerCommand::SelectTab(_)
            | ViewerCommand::BackgroundItem(_)
            | ViewerCommand::BackgroundFolder(_)
            | ViewerCommand::BackgroundFavorite(_)
            | ViewerCommand::BackgroundOpened(_)
            | ViewerCommand::OpenRoot(_)
            | ViewerCommand::OpenRecent(_)
            | ViewerCommand::OpenFavoritesIndex
            | ViewerCommand::OpenOpenedIndex
            | ViewerCommand::NewHomeTab
            | ViewerCommand::CloseTab(_)
            | ViewerCommand::ShowList
            | ViewerCommand::OpenItem(_)
    );
    Reset {
        seek,
        volume,
        tab_hover,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pixhive_application::viewing::NavGroup;
    use pixhive_domain::{
        navigation::Step,
        viewing::{Direction, DisplayMode},
    };
    use std::path::PathBuf;

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "全 ViewerCommand バリアントのリセット分類を表駆動で網羅している"
    )]
    fn reset_for_matches_command_classification_table() {
        let p = PathBuf::from("a");
        let cases = [
            (
                ViewerCommand::Seek(0),
                Reset {
                    seek: false,
                    volume: true,
                    tab_hover: false,
                },
            ),
            (
                ViewerCommand::SeekMedia(0.5),
                Reset {
                    seek: false,
                    volume: true,
                    tab_hover: false,
                },
            ),
            (
                ViewerCommand::SetVolume(0.5),
                Reset {
                    seek: false,
                    volume: false,
                    tab_hover: false,
                },
            ),
            (
                ViewerCommand::ToggleMute,
                Reset {
                    seek: false,
                    volume: false,
                    tab_hover: false,
                },
            ),
            (
                ViewerCommand::TogglePlayback,
                Reset {
                    seek: false,
                    volume: false,
                    tab_hover: false,
                },
            ),
            (
                ViewerCommand::StepMedia(Direction::Next),
                Reset {
                    seek: true,
                    volume: true,
                    tab_hover: false,
                },
            ),
            (
                ViewerCommand::Next,
                Reset {
                    seek: true,
                    volume: true,
                    tab_hover: false,
                },
            ),
            (
                ViewerCommand::Previous,
                Reset {
                    seek: true,
                    volume: true,
                    tab_hover: false,
                },
            ),
            (
                ViewerCommand::Navigate(Step::Back),
                Reset {
                    seek: true,
                    volume: true,
                    tab_hover: false,
                },
            ),
            (
                ViewerCommand::SetDisplayMode(DisplayMode::Single),
                Reset {
                    seek: true,
                    volume: true,
                    tab_hover: false,
                },
            ),
            (
                ViewerCommand::SetSpreadCover(false),
                Reset {
                    seek: true,
                    volume: true,
                    tab_hover: false,
                },
            ),
            (
                ViewerCommand::SetThumbnailEdge(224),
                Reset {
                    seek: true,
                    volume: true,
                    tab_hover: false,
                },
            ),
            (
                ViewerCommand::OpenFolder(p.clone()),
                Reset {
                    seek: true,
                    volume: true,
                    tab_hover: false,
                },
            ),
            (
                ViewerCommand::ToggleBranch {
                    group: NavGroup::Favorites,
                    path: p.clone(),
                },
                Reset {
                    seek: true,
                    volume: true,
                    tab_hover: false,
                },
            ),
            (
                ViewerCommand::MoveTab(0, 1),
                Reset {
                    seek: true,
                    volume: true,
                    tab_hover: true,
                },
            ),
            (
                ViewerCommand::SelectTab(0),
                Reset {
                    seek: true,
                    volume: true,
                    tab_hover: true,
                },
            ),
            (
                ViewerCommand::BackgroundItem(0),
                Reset {
                    seek: true,
                    volume: true,
                    tab_hover: true,
                },
            ),
            (
                ViewerCommand::BackgroundFolder(p.clone()),
                Reset {
                    seek: true,
                    volume: true,
                    tab_hover: true,
                },
            ),
            (
                ViewerCommand::BackgroundFavorite(p.clone()),
                Reset {
                    seek: true,
                    volume: true,
                    tab_hover: true,
                },
            ),
            (
                ViewerCommand::BackgroundOpened(p.clone()),
                Reset {
                    seek: true,
                    volume: true,
                    tab_hover: true,
                },
            ),
            (
                ViewerCommand::OpenRoot(p.clone()),
                Reset {
                    seek: true,
                    volume: true,
                    tab_hover: true,
                },
            ),
            (
                ViewerCommand::OpenRecent(p),
                Reset {
                    seek: true,
                    volume: true,
                    tab_hover: true,
                },
            ),
            (
                ViewerCommand::OpenFavoritesIndex,
                Reset {
                    seek: true,
                    volume: true,
                    tab_hover: true,
                },
            ),
            (
                ViewerCommand::OpenOpenedIndex,
                Reset {
                    seek: true,
                    volume: true,
                    tab_hover: true,
                },
            ),
            (
                ViewerCommand::NewHomeTab,
                Reset {
                    seek: true,
                    volume: true,
                    tab_hover: true,
                },
            ),
            (
                ViewerCommand::CloseTab(0),
                Reset {
                    seek: true,
                    volume: true,
                    tab_hover: true,
                },
            ),
            (
                ViewerCommand::ShowList,
                Reset {
                    seek: true,
                    volume: true,
                    tab_hover: true,
                },
            ),
            (
                ViewerCommand::OpenItem(0),
                Reset {
                    seek: true,
                    volume: true,
                    tab_hover: true,
                },
            ),
        ];

        for (command, expected) in cases {
            assert_eq!(reset_for(&command), expected, "command: {command:?}");
        }
    }
}
