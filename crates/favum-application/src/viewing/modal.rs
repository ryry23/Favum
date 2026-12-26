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
