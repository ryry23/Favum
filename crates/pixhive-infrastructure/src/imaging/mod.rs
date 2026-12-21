mod raster;
mod raw_preview;

use image::{
    AnimationDecoder, DynamicImage, ImageDecoder, ImageFormat, ImageReader, metadata::Orientation,
};
use pixhive_application::loading::{
    AnimationFrame, DecodedImage, DisplayResize, PixelOrder, ResizeFilter, fit_long_side,
};
use pixhive_domain::image::ImageMetadata;
use std::{
    fmt,
    io::{BufRead, Cursor, Seek},
    path::Path,
    sync::atomic::{AtomicU8, Ordering},
};

static DISPLAY_RESIZE: AtomicU8 = AtomicU8::new(0);

pub fn display_resize() -> DisplayResize {
    let bits = DISPLAY_RESIZE.load(Ordering::Relaxed);
    let filter = match bits & 0b11 {
        1 => ResizeFilter::Soft,
        2 => ResizeFilter::Sharp,
        _ => ResizeFilter::Standard,
    };
    DisplayResize {
        filter,
        linear_rgb: (bits & 0b100) != 0,
        sharpen: (bits & 0b1000) != 0,
    }
}

pub fn set_display_resize(opts: DisplayResize) {
    let filter_bits = match opts.filter {
        ResizeFilter::Standard => 0,
        ResizeFilter::Soft => 1,
        ResizeFilter::Sharp => 2,
    };
    let bits = filter_bits
        | if opts.linear_rgb { 0b100 } else { 0 }
        | if opts.sharpen { 0b1000 } else { 0 };
    DISPLAY_RESIZE.store(bits, Ordering::Relaxed);
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum ImagingError {
    Message(String),
}

impl fmt::Display for ImagingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Message(msg) => f.write_str(msg),
        }
    }
}

impl From<String> for ImagingError {
    fn from(msg: String) -> Self {
        Self::Message(msg)
    }
}

pub(super) const MAX_ALLOC: u64 = 256 * 1024 * 1024;
const MAX_SIDE: u32 = 32768;

pub(super) fn supported(path: &Path) -> bool {
    extension_is(
        path,
        &[
            "jpg", "jpeg", "jpe", "jfif", "png", "webp", "bmp", "tif", "tiff", "gif", "ico", "cr2",
            "nef", "arw", "dng", "orf", "pef", "srw",
        ],
    )
}
pub(super) fn cover_supported(path: &Path) -> bool {
    supported(path) && !raw_preview::is_raw(path)
}
fn extension_is(path: &Path, candidates: &[&str]) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            candidates
                .iter()
                .any(|candidate| candidate.eq_ignore_ascii_case(ext))
        })
}
struct FileHeader {
    size: ImageMetadata,
    orientation: Orientation,
    format: Option<ImageFormat>,
}
fn read_header(path: &Path) -> Option<FileHeader> {
    let reader = ImageReader::open(path).ok()?;
    let format = reader.format();
    let mut decoder = reader.into_decoder().ok()?;
    let (mut width, mut height) = decoder.dimensions();
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    use image::metadata::Orientation::*;
    if matches!(
        orientation,
        Rotate90 | Rotate270 | Rotate90FlipH | Rotate270FlipH
    ) {
        std::mem::swap(&mut width, &mut height);
    }
    Some(FileHeader {
        size: ImageMetadata { width, height },
        orientation,
        format,
    })
}
fn read_header_from_reader(
    reader: &mut std::io::BufReader<std::fs::File>,
    path: &Path,
) -> Option<FileHeader> {
    let format = ImageFormat::from_path(path).ok();
    let mut img_reader = ImageReader::new(reader);
    if let Some(fmt) = format {
        img_reader.set_format(fmt);
    } else {
        img_reader = img_reader.with_guessed_format().ok()?;
    }
    let format = img_reader.format();
    let mut decoder = img_reader.into_decoder().ok()?;
    let (mut width, mut height) = decoder.dimensions();
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    use image::metadata::Orientation::*;
    if matches!(
        orientation,
        Rotate90 | Rotate270 | Rotate90FlipH | Rotate270FlipH
    ) {
        std::mem::swap(&mut width, &mut height);
    }
    Some(FileHeader {
        size: ImageMetadata { width, height },
        orientation,
        format,
    })
}
pub(super) fn metadata(path: &Path) -> ImageMetadata {
    if raw_preview::is_raw(path) {
        return raw_preview::read_file(path)
            .ok()
            .and_then(|bytes| bytes_metadata(&bytes))
            .unwrap_or_default();
    }
    read_header(path).map(|h| h.size).unwrap_or_default()
}
pub(super) fn decode(
    path: &Path,
    frame_w: u32,
    frame_h: u32,
) -> Result<DecodedImage, ImagingError> {
    decode_with_options(path, frame_w, frame_h, false, DisplayResize::default())
}
pub(super) fn decode_display(
    path: &Path,
    frame_w: u32,
    frame_h: u32,
) -> Result<DecodedImage, ImagingError> {
    decode_with_options(path, frame_w, frame_h, true, display_resize())
}
fn decode_with_options(
    path: &Path,
    frame_w: u32,
    frame_h: u32,
    animate: bool,
    resize: DisplayResize,
) -> Result<DecodedImage, ImagingError> {
    if raw_preview::is_raw(path) {
        let bytes = raw_preview::read_file(path).map_err(ImagingError::from)?;
        return decode_bytes(&bytes, frame_w, frame_h);
    }
    let mut file_reader = std::fs::File::open(path).ok().map(std::io::BufReader::new);
    let header = file_reader
        .as_mut()
        .and_then(|r| read_header_from_reader(r, path));
    let (size, orientation, format) = match header {
        Some(h) => (h.size, h.orientation, h.format),
        None => (ImageMetadata::default(), Orientation::NoTransforms, None),
    };
    let edge = fit_long_side(size.width, size.height, frame_w, frame_h);
    let result = (|| -> Result<DecodedImage, Box<dyn std::error::Error>> {
        // Reuse the same BufReader across header reading and decoding; rewind before each decoder attempt.
        if let Some(ref mut r) = file_reader {
            r.rewind()?;
        }
        if animate && format == Some(ImageFormat::Gif) {
            return decode_gif_animated(path, edge);
        }
        if matches!(format, Some(ImageFormat::Png))
            && let Some(ref mut r) = file_reader
        {
            if let Some(scaled) = raster::downscale_png_read(&mut *r, edge)? {
                return Ok(raster::orient(scaled, orientation));
            }
            r.rewind()?;
        }
        if matches!(format, Some(ImageFormat::Bmp))
            && let Some(ref mut r) = file_reader
        {
            if let Some(scaled) = raster::downscale_bmp_read(&mut *r, edge)? {
                return Ok(raster::orient(scaled, orientation));
            }
            r.rewind()?;
        }
        if format != Some(ImageFormat::Jpeg) {
            let reader = match file_reader.take() {
                Some(r) => match format {
                    Some(fmt) => ImageReader::with_format(r, fmt),
                    None => ImageReader::new(r).with_guessed_format()?,
                },
                None => ImageReader::open(path)?,
            };
            return full_with(reader, edge, resize);
        }
        let bytes = match file_reader.take() {
            Some(mut r) => {
                let mut buf = Vec::new();
                std::io::Read::read_to_end(&mut r, &mut buf)?;
                buf
            }
            None => std::fs::read(path)?,
        };
        match scaled_jpeg(&bytes, edge) {
            ScaledJpeg::Ready(img) => Ok(fit_with(img, edge, resize)),
            ScaledJpeg::Full => full_with(
                ImageReader::with_format(Cursor::new(bytes), ImageFormat::Jpeg),
                edge,
                resize,
            ),
            // The original raster does not fit, and this request cannot scale it down.
            ScaledJpeg::Limited => Err(std::io::Error::other(
                "size of decoded image exceeds maximum allowed size",
            )
            .into()),
        }
    })();
    result.map_err(|e| ImagingError::Message(e.to_string()))
}
fn normalize_gif_delay_ms(numer: u32, denom: u32) -> u32 {
    let ms = numer.checked_div(denom).unwrap_or(0);
    if ms < 20 { 100 } else { ms }
}
fn decode_gif_animated(path: &Path, edge: u32) -> Result<DecodedImage, Box<dyn std::error::Error>> {
    let file = std::fs::File::open(path)?;
    let reader = std::io::BufReader::new(file);
    let mut decoder = image::codecs::gif::GifDecoder::new(reader)?;
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(MAX_ALLOC);
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    decoder.set_limits(limits)?;
    let mut frames: Vec<AnimationFrame> = Vec::new();
    let mut total_bytes: u64 = 0;
    let mut first_static: Option<DecodedImage> = None;
    let mut exceeded = false;
    for frame_res in decoder.into_frames() {
        let frame = frame_res?;
        let (numer, denom) = frame.delay().numer_denom_ms();
        let delay_ms = normalize_gif_delay_ms(numer, denom);
        let scaled = raster::shrink(frame.into_buffer(), edge);
        if first_static.is_none() {
            first_static = Some(DecodedImage::rgba(scaled.size, scaled.rgba.clone()));
        }
        total_bytes = total_bytes.saturating_add(scaled.rgba.len() as u64);
        if total_bytes > MAX_ALLOC {
            exceeded = true;
            break;
        }
        frames.push(AnimationFrame {
            size: scaled.size,
            rgba: scaled.rgba,
            delay_ms,
        });
    }
    let Some(first) = first_static else {
        return Err(std::io::Error::other("GIF contains no frames").into());
    };
    if exceeded || frames.len() <= 1 {
        return Ok(first);
    }
    Ok(DecodedImage {
        size: first.size,
        rgba: first.rgba,
        order: PixelOrder::Rgba,
        frames,
    })
}
fn bytes_metadata(bytes: &[u8]) -> Option<ImageMetadata> {
    let mut decoder = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?
        .into_decoder()
        .ok()?;
    let (mut width, mut height) = decoder.dimensions();
    if matches!(
        decoder.orientation().ok()?,
        Orientation::Rotate90
            | Orientation::Rotate270
            | Orientation::Rotate90FlipH
            | Orientation::Rotate270FlipH
    ) {
        std::mem::swap(&mut width, &mut height);
    }
    Some(ImageMetadata { width, height })
}
fn bytes_edge(bytes: &[u8], frame_w: u32, frame_h: u32) -> u32 {
    let size = bytes_metadata(bytes)
        .map(|m| (m.width, m.height))
        .unwrap_or((0, 0));
    fit_long_side(size.0, size.1, frame_w, frame_h)
}
pub(super) fn decode_bytes(
    bytes: &[u8],
    frame_w: u32,
    frame_h: u32,
) -> Result<DecodedImage, ImagingError> {
    let edge = bytes_edge(bytes, frame_w, frame_h);
    let result = (|| -> Result<DecodedImage, Box<dyn std::error::Error>> {
        let format = image::guess_format(bytes).ok();
        if matches!(format, Some(ImageFormat::Png))
            && let Some(scaled) = raster::downscale_png_read(Cursor::new(bytes), edge)?
        {
            return Ok(scaled);
        }
        if matches!(format, Some(ImageFormat::Bmp))
            && let Some(scaled) = raster::downscale_bmp_read(Cursor::new(bytes), edge)?
        {
            return Ok(scaled);
        }
        if format == Some(ImageFormat::Jpeg) {
            return match scaled_jpeg(bytes, edge) {
                ScaledJpeg::Ready(img) => Ok(fit(img, edge)),
                ScaledJpeg::Full => full(
                    ImageReader::with_format(Cursor::new(bytes), ImageFormat::Jpeg),
                    edge,
                ),
                ScaledJpeg::Limited => Err(std::io::Error::other(
                    "size of decoded image exceeds maximum allowed size",
                )
                .into()),
            };
        }
        full(
            ImageReader::new(Cursor::new(bytes)).with_guessed_format()?,
            edge,
        )
    })();
    result.map_err(|e| ImagingError::Message(e.to_string()))
}
fn full<R: BufRead + Seek>(
    reader: ImageReader<R>,
    edge: u32,
) -> Result<DecodedImage, Box<dyn std::error::Error>> {
    full_with(reader, edge, DisplayResize::default())
}
fn full_with<R: BufRead + Seek>(
    mut reader: ImageReader<R>,
    edge: u32,
    resize: DisplayResize,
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
    Ok(fit_with(img, edge, resize))
}
fn fit(img: DynamicImage, edge: u32) -> DecodedImage {
    fit_with(img, edge, DisplayResize::default())
}
fn fit_with(img: DynamicImage, edge: u32, resize: DisplayResize) -> DecodedImage {
    // The view scales up at draw time, so a smaller file stays at its own size.
    raster::shrink_with(img.into_rgba8(), edge, resize)
}
enum ScaledJpeg {
    Ready(DynamicImage),
    /// The full decoder owns the limits and error text for this file.
    Full,
    /// The original or the scaled buffer exceeds the allocation cap.
    Limited,
}
fn exceeds_alloc(width: u32, height: u32, channels: u64) -> bool {
    u64::from(width)
        .checked_mul(u64::from(height))
        .and_then(|pixels| pixels.checked_mul(channels))
        .is_none_or(|bytes| bytes > MAX_ALLOC)
}
/// Decodes a JPEG at the smallest DCT scale whose long side still covers
/// `edge`. The allocation cap is the scaled buffer, not the original raster.
/// An 8-bit gray or RGB file whose original raster exceeds the cap does not
/// fall back to the full decoder.
fn scaled_jpeg(bytes: &[u8], edge: u32) -> ScaledJpeg {
    use jpeg_decoder::PixelFormat;
    let mut decoder = jpeg_decoder::Decoder::new(bytes);
    if decoder.read_info().is_err() {
        return ScaledJpeg::Full;
    }
    let Some(info) = decoder.info() else {
        return ScaledJpeg::Full;
    };
    let (width, height) = (u32::from(info.width), u32::from(info.height));
    let channels = match info.pixel_format {
        PixelFormat::L8 => 1,
        PixelFormat::RGB24 => 3,
        _ => return ScaledJpeg::Full,
    };
    if width > MAX_SIDE || height > MAX_SIDE {
        return ScaledJpeg::Full;
    }
    let raw_over = exceeds_alloc(width, height, channels);
    let fallback = |over| {
        if over {
            ScaledJpeg::Limited
        } else {
            ScaledJpeg::Full
        }
    };
    if width.max(height) < edge.saturating_mul(2) {
        return fallback(raw_over);
    }
    let Ok(request) = u16::try_from(edge) else {
        return fallback(raw_over);
    };
    let Ok((scaled_w, scaled_h)) = decoder.scale(request, request) else {
        return fallback(raw_over);
    };
    let (scaled_w, scaled_h) = (u32::from(scaled_w), u32::from(scaled_h));
    if exceeds_alloc(scaled_w, scaled_h, channels) {
        return ScaledJpeg::Limited;
    }
    decoder.set_max_decoding_buffer_size(MAX_ALLOC as usize);
    let Ok(pixels) = decoder.decode() else {
        return fallback(raw_over);
    };
    let mut img = match info.pixel_format {
        PixelFormat::RGB24 => {
            let Some(image) = image::RgbImage::from_raw(scaled_w, scaled_h, pixels) else {
                return fallback(raw_over);
            };
            DynamicImage::ImageRgb8(image)
        }
        _ => {
            let Some(image) = image::GrayImage::from_raw(scaled_w, scaled_h, pixels) else {
                return fallback(raw_over);
            };
            DynamicImage::ImageLuma8(image)
        }
    };
    if let Some(orientation) = decoder.exif_data().and_then(Orientation::from_exif_chunk) {
        img.apply_orientation(orientation);
    }
    ScaledJpeg::Ready(img)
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
        assert_eq!(decode(&path, 160, 160).unwrap().size, [160, 80]);
        assert_eq!(decode(&path, 2048, 2048).unwrap().size, [800, 400]);
        assert_eq!(decode(&path, 4096, 1024).unwrap().size, [800, 400]);
        assert!(!metadata(&path).is_portrait());
        std::fs::write(&path, b"broken").unwrap();
        assert!(decode(&path, 160, 160).is_err());
        std::fs::remove_file(path).unwrap();
    }
    #[test]
    fn scaled_jpeg_covers_edge_and_keeps_orientation() {
        let bytes = jpeg(2000, 1000, false);
        let ScaledJpeg::Ready(scaled) = scaled_jpeg(&bytes, 256) else {
            panic!("expected a scaled jpeg");
        };
        assert_eq!((scaled.width(), scaled.height()), (500, 250));
        assert!(matches!(scaled_jpeg(&bytes, 1024), ScaledJpeg::Full));

        let rotated = jpeg(2000, 1000, true);
        let ScaledJpeg::Ready(scaled) = scaled_jpeg(&rotated, 256) else {
            panic!("expected a scaled jpeg");
        };
        assert_eq!((scaled.width(), scaled.height()), (250, 500));

        let path = temp("decoder.jpg");
        std::fs::write(&path, &rotated).unwrap();
        assert_eq!(decode(&path, 256, 256).unwrap().size, [128, 256]);
        assert!(metadata(&path).is_portrait());
        assert_eq!(decode(&path, 1024, 1024).unwrap().size, [512, 1024]);
        std::fs::write(&path, b"\xFF\xD8broken").unwrap();
        assert!(decode(&path, 256, 256).is_err());
        std::fs::remove_file(path).unwrap();
    }
    #[test]
    fn scaled_jpeg_matches_full_decode() {
        let bytes = jpeg(1600, 1200, false);
        let path = temp("compare.jpg");
        std::fs::write(&path, &bytes).unwrap();
        let fast = decode(&path, 256, 256).unwrap();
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
    /// Flat gray whose raw raster exceeds 256MiB. Every block is DC 0, so the
    /// file stays a few megabytes and the scaled buffer is the only allocation.
    fn flat_gray_jpeg(width: u16, height: u16) -> Vec<u8> {
        let mut file = Vec::new();
        image::GrayImage::from_pixel(8, 8, image::Luma([128]))
            .write_to(&mut Cursor::new(&mut file), ImageFormat::Jpeg)
            .unwrap();
        let sof = file
            .windows(2)
            .position(|marker| marker == [0xFF, 0xC0])
            .unwrap();
        file[sof + 5..sof + 7].copy_from_slice(&height.to_be_bytes());
        file[sof + 7..sof + 9].copy_from_slice(&width.to_be_bytes());
        let sos = file
            .windows(2)
            .position(|marker| marker == [0xFF, 0xDA])
            .unwrap();
        let sos_len = u16::from_be_bytes([file[sos + 2], file[sos + 3]]) as usize;
        file.truncate(sos + 2 + sos_len);
        let blocks = width.div_ceil(8) as usize * height.div_ceil(8) as usize;
        let mut acc = 0u32;
        let mut bits = 0;
        for _ in 0..blocks {
            // Standard luminance tables: DC category 0 is `00`, EOB is `1010`.
            acc = (acc << 6) | 0b001010;
            bits += 6;
            if bits >= 8 {
                bits -= 8;
                file.push(((acc >> bits) & 0xFF) as u8);
            }
        }
        if bits > 0 {
            file.push(((acc << (8 - bits)) | ((1u32 << (8 - bits)) - 1)) as u8);
        }
        file.extend_from_slice(&[0xFF, 0xD9]);
        file
    }
    #[test]
    fn oversized_jpeg_uses_the_scaled_buffer() {
        let raw = 16384u64 * 16385;
        assert!(raw > 256 * 1024 * 1024);
        let path = temp("huge.jpg");
        std::fs::write(&path, flat_gray_jpeg(16384, 16385)).unwrap();
        let thumb = decode(&path, 256, 256).unwrap();
        let view = decode(&path, 4096, 4096).unwrap();
        std::fs::remove_file(path).unwrap();
        assert_eq!(thumb.size.into_iter().max(), Some(256));
        assert_eq!(view.size.into_iter().max(), Some(4096));
        assert!(thumb.rgba.len() as u64 * 8 < raw);
        assert!(view.rgba.len() as u64 <= 256 * 1024 * 1024);
        assert!(
            view.rgba
                .chunks(4)
                .all(|pixel| pixel == [128, 128, 128, 255])
        );
    }
    #[test]
    fn frame_picks_the_long_side_that_fits() {
        let wide = temp("wide.jpg");
        std::fs::write(&wide, jpeg(2000, 1000, false)).unwrap();
        assert_eq!(decode(&wide, 2048, 256).unwrap().size, [512, 256]);
        let tall = temp("tall.jpg");
        std::fs::write(&tall, jpeg(1000, 2000, false)).unwrap();
        assert_eq!(decode(&tall, 2048, 256).unwrap().size, [128, 256]);
        std::fs::remove_file(wide).unwrap();
        std::fs::remove_file(tall).unwrap();
    }
}
