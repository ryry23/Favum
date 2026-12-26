use favum_application::browsing::ListItemMeta;
use favum_domain::media::is_audio;
use lofty::{
    file::{AudioFile, TaggedFile, TaggedFileExt},
    probe::Probe,
    tag::{Accessor, Tag},
};
use std::{path::Path, time::UNIX_EPOCH};

pub(super) const MAX_AUDIO_TAG_FILE_BYTES: u64 = 256 * 1024 * 1024;

pub(crate) fn read_item_meta(root: &Path, path: &Path) -> ListItemMeta {
    if !crate::filesystem::valid(root, path) {
        return ListItemMeta::default();
    }
    let fs_meta = std::fs::metadata(path).ok();
    let size_bytes = fs_meta
        .as_ref()
        .filter(|m| m.is_file())
        .map(std::fs::Metadata::len);
    let modified_secs = fs_meta
        .as_ref()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .and_then(|d| i64::try_from(d.as_secs()).ok());
    let mut meta = ListItemMeta {
        size_bytes,
        modified_secs,
        artist: None,
        album: None,
        duration_secs: None,
    };
    if is_audio(path) && size_bytes.unwrap_or(0) <= MAX_AUDIO_TAG_FILE_BYTES {
        fill_audio_tags(path, &mut meta);
    }
    meta
}

pub(super) fn non_empty(value: Option<std::borrow::Cow<'_, str>>) -> Option<String> {
    value
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

pub(super) fn open_tagged_audio(path: &Path) -> Option<TaggedFile> {
    if !is_audio(path) {
        return None;
    }
    if std::fs::metadata(path).ok()?.len() > MAX_AUDIO_TAG_FILE_BYTES {
        return None;
    }
    Probe::open(path).ok()?.read().ok()
}

pub(super) fn primary_tag(tagged: &TaggedFile) -> Option<&Tag> {
    tagged.primary_tag().or_else(|| tagged.tags().first())
}

fn fill_audio_tags(path: &Path, meta: &mut ListItemMeta) {
    let Ok(tagged) = Probe::open(path).and_then(|p| p.read()) else {
        return;
    };
    let secs = tagged.properties().duration().as_secs();
    if secs > 0 {
        meta.duration_secs = Some(secs);
    }
    if let Some(tag) = primary_tag(&tagged) {
        meta.artist = non_empty(tag.artist());
        meta.album = non_empty(tag.album());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn non_empty_trims_and_rejects_blank() {
        assert_eq!(non_empty(None), None);
        assert_eq!(non_empty(Some("   ".into())), None);
        assert_eq!(
            non_empty(Some("  Aoi Takahashi  ".into())),
            Some("Aoi Takahashi".into())
        );
    }

    #[test]
    fn invalid_scope_returns_empty_meta() {
        let meta = read_item_meta(Path::new("Z:\\nonexistent_root"), Path::new("missing.mp3"));
        assert_eq!(meta, ListItemMeta::default());
    }
}
