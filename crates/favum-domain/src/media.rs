use std::path::Path;

pub const AUDIO_EXT: &[&str] = &["mp3", "wav", "wma", "m4a", "aac"];

pub fn is_audio(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            AUDIO_EXT
                .iter()
                .any(|known| ext.eq_ignore_ascii_case(known))
        })
}
