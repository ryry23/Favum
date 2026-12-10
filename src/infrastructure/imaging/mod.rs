use crate::{application::loading::DecodedImage, domain::image::ImageMetadata};
use image::ImageDecoder;
use std::path::Path;

pub(super) fn supported(path: &Path) -> bool {
    path.extension().and_then(|s| s.to_str()).is_some_and(|s| {
        matches!(
            s.to_ascii_lowercase().as_str(),
            "jpg" | "jpeg" | "png" | "webp" | "bmp"
        )
    })
}
pub(super) fn metadata(path: &Path) -> ImageMetadata {
    let result = (|| -> Result<ImageMetadata, Box<dyn std::error::Error>> {
        let mut decoder = image::ImageReader::open(path)?.into_decoder()?;
        let (mut width, mut height) = decoder.dimensions();
        use image::metadata::Orientation::*;
        if matches!(
            decoder.orientation()?,
            Rotate90 | Rotate270 | Rotate90FlipH | Rotate270FlipH
        ) {
            std::mem::swap(&mut width, &mut height);
        }
        Ok(ImageMetadata { width, height })
    })();
    result.unwrap_or_default()
}
pub(super) fn decode(path: &Path, edge: u32) -> Result<DecodedImage, String> {
    let result = (|| -> Result<DecodedImage, Box<dyn std::error::Error>> {
        let mut reader = image::ImageReader::open(path)?;
        let mut limits = image::Limits::default();
        limits.max_alloc = Some(256 * 1024 * 1024);
        limits.max_image_width = Some(32768);
        limits.max_image_height = Some(32768);
        reader.limits(limits);
        let mut decoder = reader.into_decoder()?;
        let orientation = decoder.orientation()?;
        let mut img = image::DynamicImage::from_decoder(decoder)?;
        img.apply_orientation(orientation);
        let rgba = img.thumbnail(edge, edge).to_rgba8();
        Ok(DecodedImage {
            size: [rgba.width() as usize, rgba.height() as usize],
            rgba: rgba.into_raw(),
        })
    })();
    result.map_err(|e| e.to_string())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn formats_ignore_case() {
        assert!(supported(Path::new("写真.JPEG")));
        assert!(!supported(Path::new("photo.svg")));
    }
    #[test]
    fn dimensions_thumbnail_and_corruption() {
        let path =
            std::env::temp_dir().join(format!("minimal-viewer-decoder-{}.png", std::process::id()));
        image::RgbaImage::new(800, 400).save(&path).unwrap();
        assert_eq!(decode(&path, 160).unwrap().size, [160, 80]);
        assert!(!metadata(&path).is_portrait());
        std::fs::write(&path, b"broken").unwrap();
        assert!(decode(&path, 160).is_err());
        std::fs::remove_file(path).unwrap();
    }
}
