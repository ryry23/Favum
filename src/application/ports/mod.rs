use super::navigation::{Destination, Visit};
use crate::{
    application::{
        browsing::FolderContents,
        loading::{ImageRequest, ImageResult},
        settings::AppSettings,
    },
    domain::image::{ImageList, ImageMetadata},
};
use std::path::PathBuf;

pub(crate) enum BackgroundEvent {
    Visited {
        id: u64,
        result: Result<Visit, String>,
    },
    Picked(Option<PathBuf>),
    Folder {
        epoch: u64,
        path: PathBuf,
        contents: FolderContents,
    },
    Metadata {
        generation: u64,
        images: Vec<ImageMetadata>,
    },
    Image(ImageResult),
}
/// Asynchronous IO boundary. Implementations schedule work and publish completions.
pub(crate) trait BackgroundPort {
    fn visit(&mut self, id: u64, destination: Destination);
    fn set_scope(&mut self, root: PathBuf);
    fn pick_folder(&mut self);
    fn scan_folder(&mut self, epoch: u64, path: PathBuf);
    fn read_metadata(&mut self, generation: u64, images: ImageList);
    fn set_generation(&mut self, generation: u64);
    fn replace_images(&mut self, requests: Vec<ImageRequest>);
    fn poll(&mut self) -> Vec<BackgroundEvent>;
}
pub(crate) trait SettingsStore {
    fn load(&mut self) -> Result<AppSettings, String>;
    fn save(&mut self, settings: &AppSettings) -> Result<(), String>;
}
