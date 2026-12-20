use crate::application::{
    effect::{Effect, MediaEffect},
    ports::{BackgroundEvent, BackgroundPort, EffectRunner, SettingsStore},
};

#[allow(dead_code)]
pub(crate) struct Runtime {
    backend: Box<dyn BackgroundPort>,
    store: Box<dyn SettingsStore>,
}

#[allow(dead_code)]
impl Runtime {
    pub(crate) fn new(backend: Box<dyn BackgroundPort>, store: Box<dyn SettingsStore>) -> Self {
        Self { backend, store }
    }
}

impl EffectRunner for Runtime {
    fn run(&mut self, effects: Vec<Effect>) {
        for effect in effects {
            match effect {
                Effect::Visit { id, destination } => self.backend.visit(id.get(), destination),
                Effect::Activate { generation, scope } => {
                    self.backend.set_generation(generation);
                    self.backend.replace_images(Vec::new(), Vec::new());
                    self.backend.stop_media();
                    self.backend.set_scope(scope);
                }
                Effect::ScanFolder { epoch, scope, path } => {
                    self.backend.set_scope(scope);
                    self.backend.scan_folder(epoch.get(), path);
                }
                Effect::ScanCover { epoch, scope, path } => {
                    self.backend.set_scope(scope);
                    self.backend.scan_cover(epoch.get(), path);
                }
                Effect::ScanTree { epoch, scope, path } => {
                    self.backend.set_scope(scope);
                    self.backend.scan_tree(epoch.get(), path);
                }
                Effect::ReadMetadata { generation, images } => {
                    self.backend.read_metadata(generation, images);
                }
                Effect::ReadFrames {
                    generation,
                    scope,
                    path,
                } => {
                    self.backend.set_scope(scope);
                    self.backend.read_frames(generation, path);
                }
                Effect::ReplaceImages { display, prefetch } => {
                    self.backend.replace_images(display, prefetch);
                }
                Effect::TabPreview(request) => self.backend.request_tab_preview(request),
                Effect::Media(media) => match media {
                    MediaEffect::Open { generation, path } => {
                        self.backend.open_media(generation, path);
                    }
                    MediaEffect::Play => self.backend.play_media(),
                    MediaEffect::Pause => self.backend.pause_media(),
                    MediaEffect::Seek(seconds) => self.backend.seek_media(seconds),
                    MediaEffect::Stop => self.backend.stop_media(),
                    MediaEffect::SetVolume(volume) => self.backend.set_media_volume(volume),
                },
                Effect::OpenInExplorer { scope, path } => {
                    self.backend.set_scope(scope);
                    self.backend.open_in_explorer(path);
                }
                Effect::PickFolder => self.backend.pick_folder(),
                Effect::Save(settings) => {
                    let _ = self.store.save(&settings);
                }
            }
        }
    }

    fn poll(&mut self) -> Vec<BackgroundEvent> {
        self.backend.poll()
    }
}
