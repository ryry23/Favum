use std::path::Path;

pub const AUDIO_EXT: &[&str] = &["mp3", "wav", "wma", "m4a", "aac"];
pub const VIDEO_EXT: &[&str] = &["mp4", "m4v", "mov", "wmv", "avi", "3gp", "mkv"];

pub fn is_audio(path: &Path) -> bool {
    has_ext(path, AUDIO_EXT)
}

pub fn is_video(path: &Path) -> bool {
    has_ext(path, VIDEO_EXT)
}

fn has_ext(path: &Path, list: &[&str]) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| list.iter().any(|known| ext.eq_ignore_ascii_case(known)))
}
