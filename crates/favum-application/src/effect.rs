use crate::{
    browsing::FolderContents,
    ids::{Epoch, Generation, OpenId, VisitId},
    loading::ImageRequest,
    navigation::Destination,
    ports::TabPreviewRequest,
    settings::AppSettings,
};
use std::{path::PathBuf, sync::Arc};

#[derive(Clone, Debug)]
pub enum Effect {
    Visit {
        id: VisitId,
        destination: Destination,
    },
    OpenTab {
        id: OpenId,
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
    ScanItemMeta {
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
        contents: Arc<FolderContents>,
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
    LaunchExecutable {
        scope: PathBuf,
        path: PathBuf,
    },
    PickFolder,
    Save(Box<AppSettings>),
}

#[derive(Clone, Debug, PartialEq)]
pub enum MediaEffect {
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

#[derive(Default, Debug)]
pub struct Effects(Vec<Effect>);

impl Effects {
    pub fn push(&mut self, effect: Effect) {
        self.0.push(effect);
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn into_vec(self) -> Vec<Effect> {
        self.0
    }
}
