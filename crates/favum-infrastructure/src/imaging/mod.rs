mod exif_thumb;
mod gif;
mod jpeg;
mod row_binner;
use gif::decode_gif_animated;
mod raster;
mod raw_preview;
use jpeg::{ScaledJpeg, decode_jpeg_file, scaled_jpeg};

use favum_application::loading::{DecodedImage, fit_long_side};
use favum_domain::image::ImageMetadata;
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, metadata::Orientation};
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
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    let bytes = ext.as_bytes();
    match bytes.len() {
        3 => {
            let b = [
                bytes[0].to_ascii_lowercase(),
                bytes[1].to_ascii_lowercase(),
                bytes[2].to_ascii_lowercase(),
            ];
            matches!(
                &b,
                b"jpg"
                    | b"jpe"
                    | b"png"
                    | b"bmp"
                    | b"tif"
                    | b"gif"
                    | b"ico"
                    | b"cr2"
                    | b"nef"
                    | b"arw"
                    | b"dng"
                    | b"orf"
                    | b"pef"
                    | b"srw"
            )
        }
        4 => {
            let b = [
                bytes[0].to_ascii_lowercase(),
                bytes[1].to_ascii_lowercase(),
                bytes[2].to_ascii_lowercase(),
                bytes[3].to_ascii_lowercase(),
            ];
            matches!(&b, b"jpeg" | b"jfif" | b"webp" | b"tiff")
        }
        _ => false,
    }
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
fn read_header(path: &Path) -> Option<ImageMetadata> {
    let reader = ImageReader::open(path).ok()?.with_guessed_format().ok()?;
    let mut decoder = reader.into_decoder().ok()?;
    let (mut width, mut height) = decoder.dimensions();
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    if swaps_axes(orientation) {
        std::mem::swap(&mut width, &mut height);
    }
    Some(ImageMetadata { width, height })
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
                let (mut meta, jpeg_orientation, _) = bytes_header(&bytes)?;
                if swaps_axes(raw_fallback_orientation(jpeg_orientation, orientation)) {
                    std::mem::swap(&mut meta.width, &mut meta.height);
                }
                Some(meta)
            })
            .unwrap_or_default();
    }
    read_header(path).unwrap_or_default()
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
            .map(|(_, orientation, _)| orientation)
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
    let result = (|| -> Result<DecodedImage, Box<dyn std::error::Error>> {
        let file = std::fs::File::open(path)?;
        let reader = ImageReader::new(std::io::BufReader::with_capacity(64 * 1024, file))
            .with_guessed_format()?;
        let format = reader.format();
        if animate && format == Some(ImageFormat::Gif) {
            let (w, h) = reader.into_dimensions().unwrap_or((0, 0));
            return decode_gif_animated(path, fit_long_side(w, h, frame_w, frame_h));
        }
        if format == Some(ImageFormat::Jpeg) {
            return decode_jpeg_file(path, frame_w, frame_h).map_err(|e| e.to_string().into());
        }
        let mut limits = image::Limits::default();
        limits.max_alloc = Some(MAX_ALLOC);
        limits.max_image_width = Some(MAX_SIDE);
        limits.max_image_height = Some(MAX_SIDE);
        let mut reader = reader;
        reader.limits(limits);
        if matches!(format, Some(ImageFormat::Png | ImageFormat::Bmp)) {
            let mut buf = reader.into_inner();
            let header = {
                let r = ImageReader::with_format(&mut buf, format.unwrap());
                r.into_decoder().ok().map(|mut d| {
                    let (mut w, mut h) = d.dimensions();
                    let orientation = d.orientation().unwrap_or(Orientation::NoTransforms);
                    if swaps_axes(orientation) {
                        std::mem::swap(&mut w, &mut h);
                    }
                    (
                        ImageMetadata {
                            width: w,
                            height: h,
                        },
                        orientation,
                    )
                })
            };
            buf.seek(std::io::SeekFrom::Start(0))?;
            let (size, orientation) =
                header.unwrap_or((ImageMetadata::default(), Orientation::NoTransforms));
            let edge = fit_long_side(size.width, size.height, frame_w, frame_h);
            let scaled = match format.unwrap() {
                ImageFormat::Png => raster::downscale_png_read(&mut buf, edge)?,
                ImageFormat::Bmp => raster::downscale_bmp_read(&mut buf, edge)?,
                _ => None,
            };
            if let Some(scaled) = scaled {
                return Ok(raster::orient(scaled, orientation));
            }
            buf.seek(std::io::SeekFrom::Start(0))?;
            return full(ImageReader::with_format(buf, format.unwrap()), edge);
        }
        let mut decoder = reader.into_decoder()?;
        let (mut width, mut height) = decoder.dimensions();
        let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
        if swaps_axes(orientation) {
            std::mem::swap(&mut width, &mut height);
        }
        let edge = fit_long_side(width, height, frame_w, frame_h);
        let img = DynamicImage::from_decoder(decoder)?;
        Ok(raster::orient(fit(img, edge), orientation))
    })();
    result.map_err(|e| ImagingError::Message(e.to_string()))
}
pub(super) fn bytes_metadata(bytes: &[u8]) -> Option<ImageMetadata> {
    bytes_header(bytes).map(|(meta, _, _)| meta)
}
fn bytes_header(bytes: &[u8]) -> Option<(ImageMetadata, Orientation, Option<ImageFormat>)> {
    let reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let format = reader.format();
    let mut decoder = reader.into_decoder().ok()?;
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
    Some((ImageMetadata { width, height }, orientation, format))
}
pub(super) fn decode_bytes(
    bytes: &[u8],
    frame_w: u32,
    frame_h: u32,
) -> Result<DecodedImage, ImagingError> {
    let (size, orientation, format) = bytes_header(bytes)
        .map(|(m, o, f)| ((m.width, m.height), o, f))
        .unwrap_or(((0, 0), Orientation::NoTransforms, None));
    let edge = fit_long_side(size.0, size.1, frame_w, frame_h);
    let result = (|| -> Result<DecodedImage, Box<dyn std::error::Error>> {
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
        let reader = match format {
            Some(fmt) => ImageReader::with_format(Cursor::new(bytes), fmt),
            None => ImageReader::new(Cursor::new(bytes)).with_guessed_format()?,
        };
        full(reader, edge)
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
    let img = DynamicImage::from_decoder(decoder)?;
    Ok(raster::orient(fit(img, edge), orientation))
}
fn fit(img: DynamicImage, edge: u32) -> DecodedImage {
    // The view scales up at draw time, so a smaller file stays at its own size.
    match img {
        DynamicImage::ImageRgb8(rgb) => raster::shrink_rgb(rgb, edge),
        other => raster::shrink(other.into_rgba8(), edge),
    }
}
fn exceeds_alloc(width: u32, height: u32, channels: u64) -> bool {
    u64::from(width)
        .checked_mul(u64::from(height))
        .and_then(|pixels| pixels.checked_mul(channels))
        .is_none_or(|bytes| bytes > MAX_ALLOC)
}

#[cfg(test)]
mod tests;
