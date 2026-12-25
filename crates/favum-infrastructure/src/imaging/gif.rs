use super::{MAX_ALLOC, MAX_SIDE, raster};
use favum_application::loading::{AnimationFrame, DecodedImage, PixelOrder};
use image::{AnimationDecoder, ImageDecoder};
use std::path::Path;

pub(super) fn normalize_gif_delay_ms(numer: u32, denom: u32) -> u32 {
    let ms = numer.checked_div(denom).unwrap_or(0);
    if ms < 20 { 100 } else { ms }
}

pub(super) fn decode_gif_animated(
    path: &Path,
    edge: u32,
) -> Result<DecodedImage, Box<dyn std::error::Error>> {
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
        let raw = frame.into_buffer();
        if first_static.is_some() {
            let (dst_w, dst_h) =
                raster::fitted_size(raw.width(), raw.height(), edge).unwrap_or(raw.dimensions());
            let est_bytes = u64::from(dst_w)
                .saturating_mul(u64::from(dst_h))
                .saturating_mul(4);
            if total_bytes.saturating_add(est_bytes) > MAX_ALLOC {
                exceeded = true;
                break;
            }
        }
        let scaled = raster::shrink(raw, edge);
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
