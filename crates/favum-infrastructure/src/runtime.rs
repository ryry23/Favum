use favum_application::{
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
        || prev.duration != next.duration
        || prev.path != next.path
        || prev.has_video != next.has_video
        || prev.width != next.width
        || prev.height != next.height
        || prev.playing != next.playing
        || prev.ended != next.ended
        || prev.ready != next.ready
        || prev.error != next.error
        || (prev.volume - next.volume).abs() > f32::EPSILON
}

impl EffectRunner for Runtime {
    fn run(&mut self, effects: Vec<Effect>) {
        for effect in effects {
            match effect {
                Effect::Visit { id, destination } => self.backend.visit(id, destination),
                Effect::OpenTab { id, destination } => self.backend.open_tab(id, destination),
                Effect::Activate { generation, scope } => {
                    self.backend.set_generation(generation);
                    self.backend.replace_images(Vec::new(), Vec::new());
                    self.backend.stop_media();
                    self.backend.set_scope(scope);
                }
                Effect::ScanFolder { epoch, scope, path } => {
                    self.backend.scan_folder(epoch, scope, path);
                }
                Effect::ScanCover { epoch, scope, path } => {
                    self.backend.scan_cover(epoch, scope, path);
                }
                Effect::ScanItemMeta { epoch, scope, path } => {
                    self.backend.scan_item_meta(epoch, scope, path);
                }
                Effect::ScanTree { epoch, scope, path } => {
                    self.backend.scan_tree(epoch, scope, path);
                }
                Effect::ReadMetadata {
                    generation,
                    contents,
                } => {
                    self.backend.read_metadata(generation, contents);
                }
                Effect::ReadFrames {
                    generation,
                    scope,
                    path,
                } => {
                    self.backend.read_frames(generation, scope, path);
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
                    self.backend.open_in_explorer(scope, path);
                }
                Effect::LaunchExecutable { scope, path } => {
                    self.backend.launch_executable(scope, path);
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
            let mut tracked = snapshot.clone();
            tracked.bgra = None;
            self.last_media = Some(tracked);
            events.push(BackgroundEvent::Media(snapshot));
        }
        events
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn media_changed_detects_all_snapshot_fields() {
        let base = MediaSnapshot::default();
        assert!(media_changed(None, &base));
        assert!(!media_changed(Some(&base), &base));

        let mut ended = base.clone();
        ended.ended = true;
        assert!(media_changed(Some(&base), &ended));

        let mut duration = base.clone();
        duration.duration = 12.5;
        assert!(media_changed(Some(&base), &duration));

        let mut path = base.clone();
        path.path = PathBuf::from("a.mp4");
        assert!(media_changed(Some(&base), &path));

        let mut has_video = base.clone();
        has_video.has_video = true;
        assert!(media_changed(Some(&base), &has_video));

        let mut width = base.clone();
        width.width = 640;
        assert!(media_changed(Some(&base), &width));

        let mut height = base.clone();
        height.height = 480;
        assert!(media_changed(Some(&base), &height));
    }
}
