use super::{ImagingError, MAX_ALLOC, MAX_SIDE, exceeds_alloc, fit, header, raster, swaps_axes};
use favum_application::loading::{DecodedImage, fit_long_side};
use image::{DynamicImage, ImageFormat, ImageReader, metadata::Orientation};
use jpeg_decoder::PixelFormat;
use std::{io::Cursor, path::Path};

#[cfg(test)]
pub(super) enum ScaledJpeg {
    Ready(DynamicImage),
    /// The full decoder owns the limits and error text for this file.
    Full,
    /// The original or the scaled buffer exceeds the allocation cap.
    Limited,
}

enum DctResult {
    Ready {
        image: DynamicImage,
        orientation: Orientation,
        edge: u32,
    },
    Full,
    Limited,
}

fn decode_dct_core(
    bytes: &[u8],
    edge_for: impl FnOnce(u32, u32, Orientation) -> u32,
    always_decode: bool,
) -> DctResult {
    let mut decoder = jpeg_decoder::Decoder::new(bytes);
    if decoder.read_info().is_err() {
        return DctResult::Full;
    }
    let Some(info) = decoder.info() else {
        return DctResult::Full;
    };
    let (orig_w, orig_h) = (u32::from(info.width), u32::from(info.height));
    if !matches!(info.pixel_format, PixelFormat::L8 | PixelFormat::RGB24) {
        return DctResult::Full;
    }
    if orig_w == 0 || orig_h == 0 || orig_w > MAX_SIDE || orig_h > MAX_SIDE {
        return DctResult::Full;
    }
    let orientation = decoder
        .exif_data()
        .and_then(Orientation::from_exif_chunk)
        .unwrap_or(Orientation::NoTransforms);
    let edge = edge_for(orig_w, orig_h, orientation);
    let raw_over = exceeds_alloc(orig_w, orig_h, 4);
    let fallback = |over| {
        if over {
            DctResult::Limited
        } else {
            DctResult::Full
        }
    };
    let (mut scaled_w, mut scaled_h) = (orig_w, orig_h);
    if orig_w.max(orig_h) >= edge.saturating_mul(2) {
        let Ok(request) = u16::try_from(edge) else {
            return fallback(raw_over);
        };
        if let Ok((sw, sh)) = decoder.scale(request, request) {
            scaled_w = u32::from(sw);
            scaled_h = u32::from(sh);
        } else if !always_decode {
            return fallback(raw_over);
        }
    } else if !always_decode {
        return fallback(raw_over);
    }
    if exceeds_alloc(scaled_w, scaled_h, 4) {
        return DctResult::Limited;
    }
    decoder.set_max_decoding_buffer_size(MAX_ALLOC as usize);
    let Ok(pixels) = decoder.decode() else {
        return fallback(raw_over);
    };
    let image = match info.pixel_format {
        PixelFormat::RGB24 => {
            let Some(img) = image::RgbImage::from_raw(scaled_w, scaled_h, pixels) else {
                return fallback(raw_over);
            };
            DynamicImage::ImageRgb8(img)
        }
        _ => {
            let Some(img) = image::GrayImage::from_raw(scaled_w, scaled_h, pixels) else {
                return fallback(raw_over);
            };
            DynamicImage::ImageLuma8(img)
        }
    };
    DctResult::Ready {
        image,
        orientation,
        edge,
    }
}

pub(super) fn decode_jpeg_file(
    path: &Path,
    frame_w: u32,
    frame_h: u32,
) -> Result<DecodedImage, ImagingError> {
    use std::io::Read;
    let file = std::fs::File::open(path).map_err(|e| ImagingError::Message(e.to_string()))?;
    let meta_len = file
        .metadata()
        .map_err(|e| ImagingError::Message(e.to_string()))?
        .len();
    if meta_len > MAX_ALLOC {
        return Err(ImagingError::Message(
            "size of image file exceeds maximum allowed size".into(),
        ));
    }
    let mut bytes = Vec::with_capacity(meta_len as usize);
    file.take(MAX_ALLOC + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| ImagingError::Message(e.to_string()))?;
    if bytes.len() as u64 > MAX_ALLOC {
        return Err(ImagingError::Message(
            "size of image file exceeds maximum allowed size".into(),
        ));
    }
    if let Some(decoded) = decode_jpeg_bytes_fast(&bytes, frame_w, frame_h) {
        return decoded;
    }
    let edge = header::parse_bytes_header(&bytes)
        .map(|(meta, _, _)| fit_long_side(meta.width, meta.height, frame_w, frame_h))
        .unwrap_or_else(|| frame_w.max(frame_h));
    super::full(
        ImageReader::with_format(Cursor::new(&bytes), ImageFormat::Jpeg),
        edge,
    )
    .map_err(|e| ImagingError::Message(e.to_string()))
}

/// Fast single-pass JPEG decoder: uses `zune-jpeg` (via `image`) when full-resolution
/// decoding is needed, and `jpeg-decoder` DCT scaling when the image is >= 2x the target edge.
/// Returns `None` when the file should fall back to the generic full decoder path.
pub(super) fn decode_jpeg_bytes_fast(
    bytes: &[u8],
    frame_w: u32,
    frame_h: u32,
) -> Option<Result<DecodedImage, ImagingError>> {
    if let Some((meta, orientation, ImageFormat::Jpeg)) = header::parse_bytes_header(bytes) {
        let edge = fit_long_side(meta.width, meta.height, frame_w, frame_h);
        if meta.width.max(meta.height) < edge.saturating_mul(2)
            && meta.width <= MAX_SIDE
            && meta.height <= MAX_SIDE
            && !exceeds_alloc(meta.width, meta.height, 4)
        {
            let mut limits = image::Limits::default();
            limits.max_alloc = Some(MAX_ALLOC);
            limits.max_image_width = Some(MAX_SIDE);
            limits.max_image_height = Some(MAX_SIDE);
            let mut reader = ImageReader::with_format(Cursor::new(bytes), ImageFormat::Jpeg);
            reader.limits(limits);
            if let Ok(img) = reader.decode() {
                return Some(Ok(raster::orient(fit(img, edge), orientation)));
            }
        }
    }
    match decode_dct_core(
        bytes,
        |mut w, mut h, orientation| {
            if swaps_axes(orientation) {
                std::mem::swap(&mut w, &mut h);
            }
            fit_long_side(w, h, frame_w, frame_h)
        },
        true,
    ) {
        DctResult::Ready {
            image,
            orientation,
            edge,
        } => {
            let decoded = raster::orient(fit(image, edge), orientation);
            Some(Ok(decoded))
        }
        DctResult::Limited => Some(Err(ImagingError::Message(
            "size of decoded image exceeds maximum allowed size".into(),
        ))),
        DctResult::Full => None,
    }
}

/// Decodes a JPEG at the smallest DCT scale whose long side still covers
/// `edge`. The allocation cap is the scaled buffer, not the original raster.
/// An 8-bit gray or RGB file whose original raster exceeds the cap does not
/// fall back to the full decoder.
#[cfg(test)]
pub(super) fn scaled_jpeg(bytes: &[u8], edge: u32) -> ScaledJpeg {
    match decode_dct_core(bytes, |_, _, _| edge, false) {
        DctResult::Ready {
            mut image,
            orientation,
            ..
        } => {
            if orientation != Orientation::NoTransforms {
                image.apply_orientation(orientation);
            }
            ScaledJpeg::Ready(image)
        }
        DctResult::Full => ScaledJpeg::Full,
        DctResult::Limited => ScaledJpeg::Limited,
    }
}
