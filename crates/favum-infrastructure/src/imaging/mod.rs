mod exif_thumb;
mod jpeg;
mod raster;
mod raw_preview;
use jpeg::{ScaledJpeg, decode_jpeg_file, scaled_jpeg};

use favum_application::loading::{AnimationFrame, DecodedImage, PixelOrder, fit_long_side};
use favum_domain::image::ImageMetadata;
use image::{
    AnimationDecoder, DynamicImage, ImageDecoder, ImageFormat, ImageReader, metadata::Orientation,
};
use std::{
    fmt,
    io::{BufRead, Cursor, Seek},
    path::Path,
};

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

impl std::error::Error for ImagingError {}

impl From<String> for ImagingError {
    fn from(msg: String) -> Self {
        Self::Message(msg)
    }
}

pub(super) const MAX_ALLOC: u64 = 256 * 1024 * 1024;
pub(super) const MAX_SIDE: u32 = 32768;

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
fn swaps_axes(orientation: Orientation) -> bool {
    matches!(
        orientation,
        Orientation::Rotate90
            | Orientation::Rotate270
            | Orientation::Rotate90FlipH
            | Orientation::Rotate270FlipH
    )
}
fn raw_fallback_orientation(jpeg_orientation: Orientation, raw_orient: Option<u16>) -> Orientation {
    if jpeg_orientation != Orientation::NoTransforms {
        return Orientation::NoTransforms;
    }
    raw_orient
        .and_then(|v| u8::try_from(v).ok())
        .and_then(Orientation::from_exif)
        .unwrap_or(Orientation::NoTransforms)
}
pub(super) fn metadata(path: &Path) -> ImageMetadata {
    if raw_preview::is_raw(path) {
        return raw_preview::read_file(path)
            .ok()
            .and_then(|(bytes, orientation)| {
                let (mut meta, jpeg_orientation) = bytes_header(&bytes)?;
                if swaps_axes(raw_fallback_orientation(jpeg_orientation, orientation)) {
                    std::mem::swap(&mut meta.width, &mut meta.height);
                }
                Some(meta)
            })
            .unwrap_or_default();
    }
    read_header(path).map(|h| h.size).unwrap_or_default()
}
pub(super) fn decode(
    path: &Path,
    frame_w: u32,
    frame_h: u32,
) -> Result<DecodedImage, ImagingError> {
    decode_with_options(path, frame_w, frame_h, false)
}
pub(super) fn decode_display(
    path: &Path,
    frame_w: u32,
    frame_h: u32,
) -> Result<DecodedImage, ImagingError> {
    decode_with_options(path, frame_w, frame_h, true)
}
fn decode_with_options(
    path: &Path,
    frame_w: u32,
    frame_h: u32,
    animate: bool,
) -> Result<DecodedImage, ImagingError> {
    if raw_preview::is_raw(path) {
        let (bytes, raw_orient) = raw_preview::read_file(path).map_err(ImagingError::from)?;
        let jpeg_orientation = bytes_header(&bytes)
            .map(|(_, orientation)| orientation)
            .unwrap_or(Orientation::NoTransforms);
        let decoded = decode_bytes(&bytes, frame_w, frame_h)?;
        let fallback = raw_fallback_orientation(jpeg_orientation, raw_orient);
        return Ok(raster::orient(decoded, fallback));
    }
    if extension_is(path, &["jpg", "jpeg", "jpe", "jfif"]) {
        let max_frame = frame_w.max(frame_h);
        if max_frame <= 320
            && let Some(img) = exif_thumb::decode_exif_thumbnail_file(path, max_frame)
        {
            let edge = fit_long_side(img.width(), img.height(), frame_w, frame_h);
            return Ok(fit(img, edge));
        }
        return decode_jpeg_file(path, frame_w, frame_h);
    }
    let header = read_header(path);
    let (size, orientation, format) = match header {
        Some(h) => (h.size, h.orientation, h.format),
        None => (ImageMetadata::default(), Orientation::NoTransforms, None),
    };
    let edge = fit_long_side(size.width, size.height, frame_w, frame_h);
    let result = (|| -> Result<DecodedImage, Box<dyn std::error::Error>> {
        if animate && format == Some(ImageFormat::Gif) {
            return decode_gif_animated(path, edge);
        }
        if matches!(format, Some(ImageFormat::Png | ImageFormat::Bmp))
            && let Some(scaled) = raster::downscale_file(path, format.unwrap(), edge, orientation)?
        {
            return Ok(scaled);
        }
        if format == Some(ImageFormat::Jpeg) {
            return decode_jpeg_file(path, frame_w, frame_h).map_err(|e| e.to_string().into());
        }
        full(ImageReader::open(path)?.with_guessed_format()?, edge)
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
    let mut first_frame_delay_ms: u32 = 0;
    let mut exceeded = false;
    for frame_res in decoder.into_frames() {
        let frame = match frame_res {
            Ok(frame) => frame,
            Err(err) => {
                if first_static.is_some() {
                    exceeded = true;
                    break;
                }
                return Err(err.into());
            }
        };
        let (numer, denom) = frame.delay().numer_denom_ms();
        let delay_ms = normalize_gif_delay_ms(numer, denom);
        let scaled = raster::shrink(frame.into_buffer(), edge);
        let frame_bytes = scaled.rgba.len() as u64;
        total_bytes = total_bytes.saturating_add(frame_bytes);
        if first_static.is_none() {
            first_frame_delay_ms = delay_ms;
            first_static = Some(scaled);
            continue;
        }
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
    if exceeded || frames.is_empty() {
        return Ok(first);
    }
    Ok(DecodedImage {
        size: first.size,
        rgba: first.rgba,
        order: PixelOrder::Rgba,
        frames,
        first_frame_delay_ms,
    })
}
pub(super) fn bytes_metadata(bytes: &[u8]) -> Option<ImageMetadata> {
    bytes_header(bytes).map(|(meta, _)| meta)
}
fn bytes_header(bytes: &[u8]) -> Option<(ImageMetadata, Orientation)> {
    let mut decoder = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?
        .into_decoder()
        .ok()?;
    let (mut width, mut height) = decoder.dimensions();
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    if matches!(
        orientation,
        Orientation::Rotate90
            | Orientation::Rotate270
            | Orientation::Rotate90FlipH
            | Orientation::Rotate270FlipH
    ) {
        std::mem::swap(&mut width, &mut height);
    }
    Some((ImageMetadata { width, height }, orientation))
}
pub(super) fn decode_bytes(
    bytes: &[u8],
    frame_w: u32,
    frame_h: u32,
) -> Result<DecodedImage, ImagingError> {
    let (size, orientation) = bytes_header(bytes)
        .map(|(m, o)| ((m.width, m.height), o))
        .unwrap_or(((0, 0), Orientation::NoTransforms));
    let edge = fit_long_side(size.0, size.1, frame_w, frame_h);
    let result = (|| -> Result<DecodedImage, Box<dyn std::error::Error>> {
        let format = image::guess_format(bytes).ok();
        if matches!(format, Some(ImageFormat::Png))
            && let Some(scaled) = raster::downscale_png_read(Cursor::new(bytes), edge)?
        {
            return Ok(raster::orient(scaled, orientation));
        }
        if matches!(format, Some(ImageFormat::Bmp))
            && let Some(scaled) = raster::downscale_bmp_read(Cursor::new(bytes), edge)?
        {
            return Ok(scaled);
        }
        if format == Some(ImageFormat::Jpeg) {
            if let Some(img) = exif_thumb::decode_exif_thumbnail(bytes, edge) {
                return Ok(fit(img, edge));
            }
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
    raster::shrink(img.into_rgba8(), edge)
}
fn exceeds_alloc(width: u32, height: u32, channels: u64) -> bool {
    u64::from(width)
        .checked_mul(u64::from(height))
        .and_then(|pixels| pixels.checked_mul(channels))
        .is_none_or(|bytes| bytes > MAX_ALLOC)
}

#[cfg(test)]
mod tests;
