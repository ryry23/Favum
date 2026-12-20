use crate::application::{
    ids::{Epoch, Generation, VisitId},
    loading::ImageRequest,
    navigation::Destination,
    ports::{BackgroundEvent, TabPreviewRequest},
    settings::AppSettings,
    viewing::ViewerCommand,
};
use crate::domain::image::ImageList;
use std::path::PathBuf;

#[allow(dead_code)]
pub(crate) enum Msg {
    Command(ViewerCommand),
    Event(BackgroundEvent),
}

#[allow(dead_code)]
#[derive(Clone, Debug)]
pub(crate) enum Effect {
    Visit {
        id: VisitId,
        destination: Destination,
    },
    Activate {
        generation: Generation,
        scope: PathBuf,
    },
    ScanFolder {
        epoch: Epoch,
        scope: PathBuf,
        path: PathBuf,
    },
    ScanCover {
        epoch: Epoch,
        scope: PathBuf,
        path: PathBuf,
    },
    ScanTree {
        epoch: Epoch,
        scope: PathBuf,
        path: PathBuf,
    },
    ReadMetadata {
        generation: Generation,
        images: ImageList,
    },
    ReadFrames {
        generation: Generation,
        scope: PathBuf,
        path: PathBuf,
    },
    ReplaceImages {
        display: Vec<ImageRequest>,
        prefetch: Vec<ImageRequest>,
    },
    TabPreview(Option<TabPreviewRequest>),
    Media(MediaEffect),
    OpenInExplorer {
        scope: PathBuf,
        path: PathBuf,
    },
    PickFolder,
    Save(Box<AppSettings>),
}

#[allow(dead_code)]
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum MediaEffect {
    Open {
        generation: Generation,
        path: PathBuf,
    },
    Play,
    Pause,
    Seek(f64),
    Stop,
    SetVolume(f32),
}

#[allow(dead_code)]
#[derive(Default, Debug)]
pub(crate) struct Effects(Vec<Effect>);

#[allow(dead_code)]
impl Effects {
    pub(crate) fn push(&mut self, effect: Effect) {
        self.0.push(effect);
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(crate) fn into_vec(self) -> Vec<Effect> {
        self.0
    }
}
