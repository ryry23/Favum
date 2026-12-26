use super::audio_meta::{non_empty, open_tagged_audio, primary_tag};
use favum_application::loading::{DecodedImage, PixelOrder};
use lofty::{
    file::{TaggedFile, TaggedFileExt},
    picture::PictureType,
    tag::Accessor,
};
use std::path::Path;

const MAX_COVER_EDGE: u32 = 2048;

#[derive(Default)]
pub(super) struct AudioDetails {
    pub(super) cover: Option<(u32, u32, Vec<u8>)>,
    pub(super) title: Option<String>,
    pub(super) artist: Option<String>,
    pub(super) album: Option<String>,
}

pub(crate) fn decode_cover(path: &Path, width: u32, height: u32) -> Result<DecodedImage, String> {
    let tagged = open_tagged_audio(path).ok_or_else(|| "cover image not found".to_string())?;
    let bytes = find_cover_picture(&tagged).ok_or_else(|| "cover image not found".to_string())?;
    decode_cover_bytes(bytes, width, height).ok_or_else(|| "cannot open image".to_string())
}

pub(super) fn extract_audio_details(path: &Path) -> AudioDetails {
    let mut details = AudioDetails::default();
    let Some(tagged_file) = open_tagged_audio(path) else {
        return details;
    };
    if let Some(tag) = primary_tag(&tagged_file) {
        details.title = non_empty(tag.title());
        details.artist = non_empty(tag.artist());
        details.album = non_empty(tag.album());
    }
    if let Some(bytes) = find_cover_picture(&tagged_file)
        && let Some(decoded) = decode_cover_bytes(bytes, MAX_COVER_EDGE, MAX_COVER_EDGE)
    {
        let decoded = decoded.in_order(PixelOrder::Bgra);
        let [w, h] = decoded.size;
        if let (Ok(w), Ok(h)) = (u32::try_from(w), u32::try_from(h))
            && w > 0
            && h > 0
        {
            details.cover = Some((w, h, decoded.rgba));
        }
    }
    details
}

fn find_cover_picture(tagged: &TaggedFile) -> Option<&[u8]> {
    let tag = tagged
        .primary_tag()
        .filter(|t| !t.pictures().is_empty())
        .or_else(|| tagged.tags().iter().find(|t| !t.pictures().is_empty()))?;
    let picture = tag
        .pictures()
        .iter()
        .find(|p| p.pic_type() == PictureType::CoverFront)
        .or_else(|| tag.pictures().first())?;
    Some(picture.data())
}

fn decode_cover_bytes(bytes: &[u8], width: u32, height: u32) -> Option<DecodedImage> {
    let decoded = crate::imaging::decode_bytes(bytes, width, height).ok()?;
    let [w, h] = decoded.size;
    if w == 0 || h == 0 {
        return None;
    }
    Some(decoded)
}

#[cfg(test)]
mod tests {
    use super::*;
    use favum_domain::media::is_audio;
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
        let decoded = decode_cover_bytes(&png, MAX_COVER_EDGE, MAX_COVER_EDGE)
            .unwrap()
            .in_order(PixelOrder::Bgra);
        assert_eq!(decoded.size, [2, 2]);
        assert_eq!(&decoded.rgba[0..4], &[20, 10, 255, 255]);
    }

    #[test]
    fn broken_cover_returns_none() {
        assert!(decode_cover_bytes(b"not an image", MAX_COVER_EDGE, MAX_COVER_EDGE).is_none());
    }

    #[test]
    fn decode_cover_rejects_non_audio_or_missing() {
        assert!(decode_cover(Path::new("video.mp4"), 224, 224).is_err());
        assert!(decode_cover(Path::new("missing.mp3"), 224, 224).is_err());
    }
}
