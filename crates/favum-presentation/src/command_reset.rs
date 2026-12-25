use favum_application::viewing::ViewerCommand;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Reset {
    pub seek: bool,
    pub volume: bool,
    pub tab_hover: bool,
    pub clicks: bool,
}

pub(super) fn reset_for(command: &ViewerCommand) -> Reset {
    let seek = !matches!(
        command,
        ViewerCommand::Seek(_)
            | ViewerCommand::SeekMedia(_)
            | ViewerCommand::SeekMediaBy(_)
            | ViewerCommand::SetVolume(_)
            | ViewerCommand::StepVolume(_)
            | ViewerCommand::ToggleMute
            | ViewerCommand::TogglePlayback
    );
    let volume = !matches!(
        command,
        ViewerCommand::SetVolume(_)
            | ViewerCommand::StepVolume(_)
            | ViewerCommand::ToggleMute
            | ViewerCommand::TogglePlayback
    );
    let tab_hover = matches!(
        command,
        ViewerCommand::MoveTab(..)
            | ViewerCommand::SelectTab(_)
            | ViewerCommand::BackgroundItem(_)
            | ViewerCommand::BackgroundFolder(_)
            | ViewerCommand::BackgroundBookmark(_)
            | ViewerCommand::BackgroundLibrary(_)
            | ViewerCommand::OpenRoot(_)
            | ViewerCommand::OpenRecent(_)
            | ViewerCommand::NewHomeTab
            | ViewerCommand::OpenBookmark(_)
            | ViewerCommand::OpenLibrary(_)
            | ViewerCommand::CloseTab(_)
            | ViewerCommand::RestoreTab
            | ViewerCommand::ShowList
            | ViewerCommand::OpenItem(_)
    );
    let clicks = !matches!(command, ViewerCommand::TogglePlayback);
    Reset {
        seek,
        volume,
        tab_hover,
        clicks,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use favum_domain::{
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
                    clicks: true,
                },
            ),
            (
                ViewerCommand::SeekMedia(0.5),
                Reset {
                    seek: false,
                    volume: true,
                    tab_hover: false,
                    clicks: true,
                },
            ),
            (
                ViewerCommand::SeekMediaBy(10.0),
                Reset {
                    seek: false,
                    volume: true,
                    tab_hover: false,
                    clicks: true,
                },
            ),
            (
                ViewerCommand::SetVolume(0.5),
                Reset {
                    seek: false,
                    volume: false,
                    tab_hover: false,
                    clicks: true,
                },
            ),
            (
                ViewerCommand::StepVolume(0.05),
                Reset {
                    seek: false,
                    volume: false,
                    tab_hover: false,
                    clicks: true,
                },
            ),
            (
                ViewerCommand::ToggleMute,
                Reset {
                    seek: false,
                    volume: false,
                    tab_hover: false,
                    clicks: true,
                },
            ),
            (
                ViewerCommand::TogglePlayback,
                Reset {
                    seek: false,
                    volume: false,
                    tab_hover: false,
                    clicks: false,
                },
            ),
            (
                ViewerCommand::StepMedia(Direction::Next),
                Reset {
                    seek: true,
                    volume: true,
                    tab_hover: false,
                    clicks: true,
                },
            ),
            (
                ViewerCommand::Next,
                Reset {
                    seek: true,
                    volume: true,
                    tab_hover: false,
                    clicks: true,
                },
            ),
            (
                ViewerCommand::Previous,
                Reset {
                    seek: true,
                    volume: true,
                    tab_hover: false,
                    clicks: true,
                },
            ),
            (
                ViewerCommand::Navigate(Step::Back),
                Reset {
                    seek: true,
                    volume: true,
                    tab_hover: false,
                    clicks: true,
                },
            ),
            (
                ViewerCommand::SetDisplayMode(DisplayMode::Single),
                Reset {
                    seek: true,
                    volume: true,
                    tab_hover: false,
                    clicks: true,
                },
            ),
            (
                ViewerCommand::SetSpreadCover(false),
                Reset {
                    seek: true,
                    volume: true,
                    tab_hover: false,
                    clicks: true,
                },
            ),
            (
                ViewerCommand::SetThumbnailEdge(224),
                Reset {
                    seek: true,
                    volume: true,
                    tab_hover: false,
                    clicks: true,
                },
            ),
            (
                ViewerCommand::OpenFolder(p.clone()),
                Reset {
                    seek: true,
                    volume: true,
                    tab_hover: false,
                    clicks: true,
                },
            ),
            (
                ViewerCommand::ToggleBranch(p.clone()),
                Reset {
                    seek: true,
                    volume: true,
                    tab_hover: false,
                    clicks: true,
                },
            ),
            (
                ViewerCommand::MoveTab(0, 1),
                Reset {
                    seek: true,
                    volume: true,
                    tab_hover: true,
                    clicks: true,
                },
            ),
            (
                ViewerCommand::SelectTab(0),
                Reset {
                    seek: true,
                    volume: true,
                    tab_hover: true,
                    clicks: true,
                },
            ),
            (
                ViewerCommand::BackgroundItem(0),
                Reset {
                    seek: true,
                    volume: true,
                    tab_hover: true,
                    clicks: true,
                },
            ),
            (
                ViewerCommand::BackgroundFolder(p.clone()),
                Reset {
                    seek: true,
                    volume: true,
                    tab_hover: true,
                    clicks: true,
                },
            ),
            (
                ViewerCommand::BackgroundBookmark(p.clone()),
                Reset {
                    seek: true,
                    volume: true,
                    tab_hover: true,
                    clicks: true,
                },
            ),
            (
                ViewerCommand::BackgroundLibrary(p.clone()),
                Reset {
                    seek: true,
                    volume: true,
                    tab_hover: true,
                    clicks: true,
                },
            ),
            (
                ViewerCommand::OpenRoot(p.clone()),
                Reset {
                    seek: true,
                    volume: true,
                    tab_hover: true,
                    clicks: true,
                },
            ),
            (
                ViewerCommand::OpenRecent(p),
                Reset {
                    seek: true,
                    volume: true,
                    tab_hover: true,
                    clicks: true,
                },
            ),
            (
                ViewerCommand::NewHomeTab,
                Reset {
                    seek: true,
                    volume: true,
                    tab_hover: true,
                    clicks: true,
                },
            ),
            (
                ViewerCommand::CloseTab(0),
                Reset {
                    seek: true,
                    volume: true,
                    tab_hover: true,
                    clicks: true,
                },
            ),
            (
                ViewerCommand::RestoreTab,
                Reset {
                    seek: true,
                    volume: true,
                    tab_hover: true,
                    clicks: true,
                },
            ),
            (
                ViewerCommand::ShowList,
                Reset {
                    seek: true,
                    volume: true,
                    tab_hover: true,
                    clicks: true,
                },
            ),
            (
                ViewerCommand::OpenItem(0),
                Reset {
                    seek: true,
                    volume: true,
                    tab_hover: true,
                    clicks: true,
                },
            ),
        ];

        for (command, expected) in cases {
            assert_eq!(reset_for(&command), expected, "command: {command:?}");
        }
    }
}
