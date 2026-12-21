use lofty::{file::TaggedFileExt, picture::PictureType, probe::Probe};
use std::path::Path;

pub(super) const AUDIO_EXT: &[&str] = &["mp3", "wav", "wma", "m4a", "aac"];
const MAX_COVER_EDGE: u32 = 2048;

pub(super) fn is_audio(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            AUDIO_EXT
                .iter()
                .any(|known| ext.eq_ignore_ascii_case(known))
        })
}

const MAX_COVER_FILE_BYTES: u64 = 256 * 1024 * 1024;

pub(super) fn extract_cover(path: &Path) -> Option<(u32, u32, Vec<u8>)> {
    if !is_audio(path) {
        return None;
    }
    if std::fs::metadata(path).ok()?.len() > MAX_COVER_FILE_BYTES {
        return None;
    }
    let tagged_file = Probe::open(path).ok()?.read().ok()?;
    let tag = tagged_file
        .primary_tag()
        .filter(|t| !t.pictures().is_empty())
        .or_else(|| tagged_file.tags().iter().find(|t| !t.pictures().is_empty()))?;
    let picture = tag
        .pictures()
        .iter()
        .find(|p| p.pic_type() == PictureType::CoverFront)
        .or_else(|| tag.pictures().first())?;
    decode_cover_bytes(picture.data())
}

fn decode_cover_bytes(bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    let decoded = crate::imaging::decode_bytes(bytes, MAX_COVER_EDGE, MAX_COVER_EDGE)
        .ok()?
        .in_order(pixhive_application::loading::PixelOrder::Bgra);
    let [width, height] = decoded.size;
    if width == 0 || height == 0 {
        return None;
    }
    let width = u32::try_from(width).ok()?;
    let height = u32::try_from(height).ok()?;
    Some((width, height, decoded.rgba))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn audio_extensions_ignore_case() {
        assert!(is_audio(Path::new("song.MP3")));
        assert!(is_audio(Path::new("song.wav")));
        assert!(is_audio(Path::new("song.wma")));
        assert!(is_audio(Path::new("song.m4a")));
        assert!(is_audio(Path::new("song.aac")));
        assert!(!is_audio(Path::new("video.mp4")));
        assert!(!is_audio(Path::new("cover.jpg")));
    }

    #[test]
    fn decode_cover_swaps_red_and_blue() {
        let img = image::RgbaImage::from_pixel(2, 2, image::Rgba([255, 10, 20, 255]));
        let mut png = Vec::new();
        img.write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let (w, h, bgra) = decode_cover_bytes(&png).unwrap();
        assert_eq!((w, h), (2, 2));
        assert_eq!(&bgra[0..4], &[20, 10, 255, 255]);
    }

    #[test]
    fn broken_cover_returns_none() {
        assert!(decode_cover_bytes(b"not an image").is_none());
    }
}
