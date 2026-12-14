use crate::{application::loading::DecodedImage, domain::image::ImageMetadata};
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, metadata::Orientation};
use std::{
    io::{BufRead, Cursor, Seek},
    path::Path,
};

const MAX_ALLOC: u64 = 256 * 1024 * 1024;
const MAX_SIDE: u32 = 32768;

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
        let mut decoder = ImageReader::open(path)?.into_decoder()?;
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
        let reader = ImageReader::open(path)?;
        if reader.format() != Some(ImageFormat::Jpeg) {
            return full(reader, edge);
        }
        let bytes = std::fs::read(path)?;
        match scaled_jpeg(&bytes, edge) {
            Some(img) => Ok(fit(img, edge)),
            None => full(
                ImageReader::with_format(Cursor::new(bytes), ImageFormat::Jpeg),
                edge,
            ),
        }
    })();
    result.map_err(|e| e.to_string())
}
fn full<R: BufRead + Seek>(
    mut reader: ImageReader<R>,
    edge: u32,
) -> Result<DecodedImage, Box<dyn std::error::Error>> {
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(MAX_ALLOC);
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    reader.limits(limits);
    let mut decoder = reader.into_decoder()?;
    let orientation = decoder.orientation()?;
    let mut img = DynamicImage::from_decoder(decoder)?;
    img.apply_orientation(orientation);
    Ok(fit(img, edge))
}
fn fit(img: DynamicImage, edge: u32) -> DecodedImage {
    // The view scales up at draw time, so a smaller file stays at its own size.
    let (width, height) = (img.width(), img.height());
    let fitted = if width.max(height) > edge {
        img.thumbnail(edge, edge)
    } else {
        img
    };
    let rgba = fitted.to_rgba8();
    DecodedImage {
        size: [rgba.width() as usize, rgba.height() as usize],
        rgba: rgba.into_raw(),
    }
}
/// Decodes a JPEG at the smallest DCT scale whose long side still covers
/// `edge`. `None` leaves the file to the full decoder, which owns the limits
/// and error messages for anything this path does not handle.
fn scaled_jpeg(bytes: &[u8], edge: u32) -> Option<DynamicImage> {
    use jpeg_decoder::PixelFormat;
    let mut decoder = jpeg_decoder::Decoder::new(bytes);
    decoder.read_info().ok()?;
    let info = decoder.info()?;
    let (width, height) = (u32::from(info.width), u32::from(info.height));
    let channels = match info.pixel_format {
        PixelFormat::L8 => 1,
        PixelFormat::RGB24 => 3,
        _ => return None,
    };
    if width.max(height) < edge.saturating_mul(2)
        || width > MAX_SIDE
        || height > MAX_SIDE
        || u64::from(width) * u64::from(height) * channels > MAX_ALLOC
    {
        return None;
    }
    let request = u16::try_from(edge).ok()?;
    let (width, height) = decoder.scale(request, request).ok()?;
    decoder.set_max_decoding_buffer_size(MAX_ALLOC as usize);
    let pixels = decoder.decode().ok()?;
    let (width, height) = (u32::from(width), u32::from(height));
    let mut img = match info.pixel_format {
        PixelFormat::RGB24 => {
            DynamicImage::ImageRgb8(image::RgbImage::from_raw(width, height, pixels)?)
        }
        _ => DynamicImage::ImageLuma8(image::GrayImage::from_raw(width, height, pixels)?),
    };
    if let Some(orientation) = decoder.exif_data().and_then(Orientation::from_exif_chunk) {
        img.apply_orientation(orientation);
    }
    Some(img)
}
#[cfg(test)]
mod tests {
    use super::*;
    fn temp(name: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!("pixhive-{}-{name}", std::process::id()))
    }
    /// Gradient JPEG, optionally tagged with EXIF orientation 6 (rotate 90°).
    fn jpeg(width: u32, height: u32, rotated: bool) -> Vec<u8> {
        let img = image::RgbImage::from_fn(width, height, |x, y| {
            image::Rgb([(x * 255 / width) as u8, (y * 255 / height) as u8, 128])
        });
        let mut out = Vec::new();
        img.write_to(&mut Cursor::new(&mut out), ImageFormat::Jpeg)
            .unwrap();
        if rotated {
            let mut exif = b"Exif\0\0II*\0\x08\0\0\0\x01\0".to_vec();
            exif.extend_from_slice(&[0x12, 0x01, 3, 0, 1, 0, 0, 0, 6, 0, 0, 0, 0, 0, 0, 0]);
            let mut app1 = vec![0xFF, 0xE1];
            app1.extend_from_slice(&(exif.len() as u16 + 2).to_be_bytes());
            app1.extend_from_slice(&exif);
            out.splice(2..2, app1);
        }
        out
    }
    #[test]
    fn formats_ignore_case() {
        assert!(supported(Path::new("写真.JPEG")));
        assert!(!supported(Path::new("photo.svg")));
    }
    #[test]
    fn dimensions_thumbnail_and_corruption() {
        let path = temp("decoder.png");
        image::RgbaImage::new(800, 400).save(&path).unwrap();
        assert_eq!(decode(&path, 160).unwrap().size, [160, 80]);
        assert_eq!(decode(&path, 2048).unwrap().size, [800, 400]);
        assert!(!metadata(&path).is_portrait());
        std::fs::write(&path, b"broken").unwrap();
        assert!(decode(&path, 160).is_err());
        std::fs::remove_file(path).unwrap();
    }
    #[test]
    fn scaled_jpeg_covers_edge_and_keeps_orientation() {
        let bytes = jpeg(2000, 1000, false);
        let scaled = scaled_jpeg(&bytes, 256).unwrap();
        assert_eq!((scaled.width(), scaled.height()), (500, 250));
        assert!(scaled_jpeg(&bytes, 1024).is_none());

        let rotated = jpeg(2000, 1000, true);
        let scaled = scaled_jpeg(&rotated, 256).unwrap();
        assert_eq!((scaled.width(), scaled.height()), (250, 500));

        let path = temp("decoder.jpg");
        std::fs::write(&path, &rotated).unwrap();
        assert_eq!(decode(&path, 256).unwrap().size, [128, 256]);
        assert!(metadata(&path).is_portrait());
        assert_eq!(decode(&path, 1024).unwrap().size, [512, 1024]);
        std::fs::write(&path, b"\xFF\xD8broken").unwrap();
        assert!(decode(&path, 256).is_err());
        std::fs::remove_file(path).unwrap();
    }
    #[test]
    fn scaled_jpeg_matches_full_decode() {
        let bytes = jpeg(1600, 1200, false);
        let path = temp("compare.jpg");
        std::fs::write(&path, &bytes).unwrap();
        let fast = decode(&path, 256).unwrap();
        let slow = full(
            ImageReader::with_format(Cursor::new(bytes), ImageFormat::Jpeg),
            256,
        )
        .unwrap();
        std::fs::remove_file(path).unwrap();
        assert_eq!(fast.size, slow.size);
        let diff = fast
            .rgba
            .iter()
            .zip(&slow.rgba)
            .map(|(a, b)| u64::from(a.abs_diff(*b)))
            .sum::<u64>()
            / fast.rgba.len() as u64;
        assert!(diff <= 4, "mean channel difference {diff}");
    }
}
