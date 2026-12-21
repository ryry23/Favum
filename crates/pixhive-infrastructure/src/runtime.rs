use pixhive_application::{
    effect::{Effect, MediaEffect},
    ports::{BackgroundEvent, BackgroundPort, EffectRunner, MediaSnapshot, SettingsStore},
};

pub struct Runtime {
    backend: Box<dyn BackgroundPort>,
    store: Box<dyn SettingsStore>,
    last_media: Option<MediaSnapshot>,
    pending_events: Vec<BackgroundEvent>,
}

impl Runtime {
    pub fn new(backend: Box<dyn BackgroundPort>, store: Box<dyn SettingsStore>) -> Self {
        Self {
            backend,
            store,
            last_media: None,
            pending_events: Vec::new(),
        }
    }
}

fn media_changed(prev: Option<&MediaSnapshot>, next: &MediaSnapshot) -> bool {
    let Some(prev) = prev else {
        return true;
    };
    prev.generation != next.generation
        || prev.frame_id != next.frame_id
        || (prev.position - next.position).abs() > f64::EPSILON
        || prev.playing != next.playing
        || prev.ready != next.ready
        || prev.error != next.error
        || (prev.volume - next.volume).abs() > f32::EPSILON
}

impl EffectRunner for Runtime {
    fn set_display_resize(&mut self, opts: pixhive_application::loading::DisplayResize) {
        crate::imaging::set_display_resize(opts);
    }
    fn run(&mut self, effects: Vec<Effect>) {
        for effect in effects {
            match effect {
                Effect::Visit { id, destination } => self.backend.visit(id, destination),
                Effect::Activate { generation, scope } => {
                    self.backend.set_generation(generation);
                    self.backend.replace_images(Vec::new(), Vec::new());
                    self.backend.stop_media();
                    self.backend.set_scope(scope);
                }
                Effect::ScanFolder { epoch, scope, path } => {
                    self.backend.set_scope(scope);
                    self.backend.scan_folder(epoch, path);
                }
                Effect::ScanCover { epoch, scope, path } => {
                    self.backend.set_scope(scope);
                    self.backend.scan_cover(epoch, path);
                }
                Effect::ScanTree { epoch, scope, path } => {
                    self.backend.set_scope(scope);
                    self.backend.scan_tree(epoch, path);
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
                    if let Err(error) = self.store.save(&settings) {
                        self.pending_events.push(BackgroundEvent::SaveFailed(error));
                    }
                }
            }
        }
    }

    fn poll(&mut self) -> Vec<BackgroundEvent> {
        let mut events = std::mem::take(&mut self.pending_events);
        events.extend(self.backend.poll());
        let snapshot = self.backend.media_snapshot();
        if media_changed(self.last_media.as_ref(), &snapshot) {
            self.last_media = Some(snapshot.clone());
            events.push(BackgroundEvent::Media(snapshot));
        }
        events
    }
}
