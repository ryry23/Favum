use super::navigation::{Destination, Visit};
use crate::{
    browsing::{FolderContents, ListItemMeta},
    error::ViewerError,
    ids::{Epoch, Generation, OpenId, PreviewId, VisitId},
    loading::{DecodedImage, ImageRequest, ImageResult},
    settings::AppSettings,
};
use favum_domain::image::ImageMetadata;
use std::{path::PathBuf, sync::Arc};

#[derive(Clone)]
pub struct MediaSnapshot {
    pub generation: Generation,
    pub path: PathBuf,
    pub duration: f64,
    pub position: f64,
    pub playing: bool,
    pub ended: bool,
    pub has_video: bool,
    pub width: u32,
    pub height: u32,
    pub bgra: Option<Arc<Vec<u8>>>,
    /// 描画・キャッシュ更新の検知だけに使う単調増加の連番（相関 ID ではないため `u64` のままにする）。
    pub frame_id: u64,
    pub error: Option<ViewerError>,
    pub ready: bool,
    pub volume: f32,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
}
impl Default for MediaSnapshot {
    fn default() -> Self {
        Self {
            generation: Generation::default(),
            path: PathBuf::new(),
            duration: 0.,
            position: 0.,
            playing: false,
            ended: false,
            has_video: false,
            width: 0,
            height: 0,
            bgra: None,
            frame_id: 0,
            error: None,
            ready: false,
            volume: 1.,
            title: None,
            artist: None,
            album: None,
        }
    }
}
pub fn clamp_volume(volume: f32) -> f32 {
    if volume.is_nan() {
        1.
    } else {
        volume.clamp(0., 1.)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TabPreviewTarget {
    pub root: PathBuf,
    pub path: PathBuf,
    pub frame: Option<u32>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TabPreviewRequest {
    pub id: PreviewId,
    pub target: TabPreviewTarget,
    pub edge: u32,
}
pub enum BackgroundEvent {
    TabPreview {
        id: PreviewId,
        result: Result<DecodedImage, ViewerError>,
    },
    Visited {
        id: VisitId,
        result: Result<Visit, ViewerError>,
    },
    TabOpened {
        id: OpenId,
        result: Result<Visit, ViewerError>,
    },
    ExplorerOpened(Result<(), ViewerError>),
    ExecutableLaunched(Result<(), ViewerError>),
    Picked(Option<PathBuf>),
    Folder {
        epoch: Epoch,
        path: PathBuf,
        contents: FolderContents,
    },
    /// Natural-order first image of a child folder. Absent when that folder has no image.
    Cover {
        epoch: Epoch,
        path: PathBuf,
        image: Option<PathBuf>,
    },
    ItemMeta {
        epoch: Epoch,
        path: PathBuf,
        meta: ListItemMeta,
    },
    /// Child folder names for the tree. Image and document lists stay out of this result.
    Tree {
        epoch: Epoch,
        path: PathBuf,
        folders: Vec<PathBuf>,
    },
    Metadata {
        generation: Generation,
        images: Vec<ImageMetadata>,
    },
    Frames {
        generation: Generation,
        path: PathBuf,
        result: Result<Vec<ImageMetadata>, ViewerError>,
    },
    Image(ImageResult),
    Media(MediaSnapshot),
    SaveFailed(ViewerError),
}
/// Asynchronous IO boundary. Implementations schedule work and publish completions.
pub trait EffectRunner {
    fn run(&mut self, effects: Vec<crate::effect::Effect>);
    fn poll(&mut self) -> Vec<BackgroundEvent>;
}
pub trait BackgroundPort {
    fn request_tab_preview(&mut self, request: Option<TabPreviewRequest>);
    fn visit(&mut self, id: VisitId, destination: Destination);
    fn open_tab(&mut self, id: OpenId, destination: Destination);
    fn set_scope(&mut self, root: PathBuf);
    fn open_in_explorer(&mut self, scope: PathBuf, path: PathBuf);
    fn launch_executable(&mut self, scope: PathBuf, path: PathBuf);
    fn pick_folder(&mut self);
    fn scan_folder(&mut self, epoch: Epoch, scope: PathBuf, path: PathBuf);
    fn scan_cover(&mut self, epoch: Epoch, scope: PathBuf, path: PathBuf);
    fn scan_item_meta(&mut self, _epoch: Epoch, _scope: PathBuf, _path: PathBuf) {}
    fn scan_tree(&mut self, epoch: Epoch, scope: PathBuf, path: PathBuf);
    fn read_metadata(
        &mut self,
        generation: Generation,
        contents: std::sync::Arc<crate::browsing::FolderContents>,
    );
    fn read_frames(&mut self, generation: Generation, scope: PathBuf, path: PathBuf);
    fn set_generation(&mut self, generation: Generation);
    /// Replaces queued decodes. `display` never waits behind `prefetch`; each list is in priority order.
    fn replace_images(&mut self, display: Vec<ImageRequest>, prefetch: Vec<ImageRequest>);
    fn open_media(&mut self, generation: Generation, path: PathBuf);
    fn play_media(&mut self);
    fn pause_media(&mut self);
    fn seek_media(&mut self, seconds: f64);
    fn stop_media(&mut self);
    fn set_media_volume(&mut self, volume: f32);
    fn media_snapshot(&mut self) -> MediaSnapshot;
    fn poll(&mut self) -> Vec<BackgroundEvent>;
}
pub trait SettingsStore {
    fn load(&mut self) -> Result<AppSettings, ViewerError>;
    fn save(&mut self, settings: &AppSettings) -> Result<(), ViewerError>;
}

#[cfg(test)]
mod tests {
    use super::clamp_volume;

    #[test]
    fn clamp_volume_handles_non_finite_values() {
        assert!(clamp_volume(f32::NAN).is_finite());
        assert_eq!(clamp_volume(f32::NAN), 1.0);
        assert_eq!(clamp_volume(f32::INFINITY), 1.0);
        assert_eq!(clamp_volume(f32::NEG_INFINITY), 0.0);
        assert_eq!(clamp_volume(-0.5), 0.0);
        assert_eq!(clamp_volume(1.5), 1.0);
        assert_eq!(clamp_volume(0.35), 0.35);
    }
}
