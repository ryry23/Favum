use super::row_binner::bin_rows_png;
use super::{MAX_SIDE, exceeds_alloc};
use favum_application::loading::DecodedImage;
use image::{DynamicImage, metadata::Orientation};
use std::io::{BufRead, Read, Seek, SeekFrom};

pub(super) fn fitted_size(width: u32, height: u32, edge: u32) -> Option<(u32, u32)> {
    let long = width.max(height);
    if width == 0 || height == 0 || long <= edge {
        return None;
    }
    Some(if width >= height {
        let height = (u64::from(height) * u64::from(edge) / u64::from(width)).max(1) as u32;
        (edge, height)
    } else {
        let width = (u64::from(width) * u64::from(edge) / u64::from(height)).max(1) as u32;
        (width, edge)
    })
}

/// Shrink a decoded image on this thread, avoiding an intermediate RGBA8 copy for RGB8/Luma8
/// by resizing in native channel layout and converting straight to BGRA8.
pub(super) fn shrink_dynamic(img: DynamicImage, edge: u32) -> DecodedImage {
    match img {
        DynamicImage::ImageRgb8(rgb) => shrink_rgb_to_bgra(rgb, edge),
        DynamicImage::ImageLuma8(gray) => shrink_luma_to_bgra(gray, edge),
        other => shrink(other.into_rgba8(), edge),
    }
}

fn shrink_rgb_to_bgra(src: image::RgbImage, edge: u32) -> DecodedImage {
    let (w, h) = (src.width(), src.height());
    if let Some((dst_w, dst_h)) = fitted_size(w, h, edge) {
        return resize_rgb_to_bgra_bilinear(
            w as usize,
            h as usize,
            src.as_raw(),
            dst_w as usize,
            dst_h as usize,
        );
    }
    let rgb = src.into_raw();
    let pixels = w as usize * h as usize;
    let mut bgra = vec![0u8; pixels * 4];
    for (dst, src_px) in bgra
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(rgb.as_chunks::<3>().0)
    {
        dst[0] = src_px[2];
        dst[1] = src_px[1];
        dst[2] = src_px[0];
        dst[3] = 255;
    }
    DecodedImage::bgra([w as usize, h as usize], bgra)
}

/// Fused bilinear RGB8 -> BGRA8 resize in a single output allocation (plus 1-D x LUT).
/// Avoids `fast_image_resize`'s `dst_w + dst_h` small Vec<i16> allocations and intermediate RGB buffer.
fn resize_rgb_to_bgra_bilinear(
    src_w: usize,
    src_h: usize,
    src: &[u8],
    dst_w: usize,
    dst_h: usize,
) -> DecodedImage {
    if src_w == 0 || src_h == 0 || dst_w == 0 || dst_h == 0 {
        return DecodedImage::bgra([0, 0], Vec::new());
    }
    // Precompute horizontal source indices and fixed-point (0..=256) weights once.
    let mut x_lut: Vec<(usize, usize, u32)> = Vec::with_capacity(dst_w);
    let x_scale = src_w as f64 / dst_w as f64;
    let x_max = src_w - 1;
    for dx in 0..dst_w {
        let sx = ((dx as f64 + 0.5) * x_scale - 0.5).clamp(0.0, x_max as f64);
        let x0 = sx.floor() as usize;
        let x1 = (x0 + 1).min(x_max);
        let fx = ((sx - x0 as f64) * 256.0).round() as u32;
        x_lut.push((x0 * 3, x1 * 3, fx));
    }

    let y_scale = src_h as f64 / dst_h as f64;
    let y_max = src_h - 1;
    let stride = src_w * 3;
    let mut bgra = vec![0u8; dst_w * dst_h * 4];

    for dy in 0..dst_h {
        let sy = ((dy as f64 + 0.5) * y_scale - 0.5).clamp(0.0, y_max as f64);
        let y0 = sy.floor() as usize;
        let y1 = (y0 + 1).min(y_max);
        let fy = ((sy - y0 as f64) * 256.0).round() as u32;
        let ify = 256 - fy;

        let row0 = &src[y0 * stride..y0 * stride + stride];
        let row1 = &src[y1 * stride..y1 * stride + stride];
        let dst_row = &mut bgra[dy * dst_w * 4..(dy + 1) * dst_w * 4];

        for (dst_px, &(o0, o1, fx)) in dst_row.as_chunks_mut::<4>().0.iter_mut().zip(&x_lut) {
            let ifx = 256 - fx;
            let w00 = ifx * ify;
            let w01 = fx * ify;
            let w10 = ifx * fy;
            let w11 = fx * fy;
            let r = (u32::from(row0[o0]) * w00
                + u32::from(row0[o1]) * w01
                + u32::from(row1[o0]) * w10
                + u32::from(row1[o1]) * w11
                + 32768)
                >> 16;
            let g = (u32::from(row0[o0 + 1]) * w00
                + u32::from(row0[o1 + 1]) * w01
                + u32::from(row1[o0 + 1]) * w10
                + u32::from(row1[o1 + 1]) * w11
                + 32768)
                >> 16;
            let b = (u32::from(row0[o0 + 2]) * w00
                + u32::from(row0[o1 + 2]) * w01
                + u32::from(row1[o0 + 2]) * w10
                + u32::from(row1[o1 + 2]) * w11
                + 32768)
                >> 16;
            dst_px[0] = b as u8;
            dst_px[1] = g as u8;
            dst_px[2] = r as u8;
            dst_px[3] = 255;
        }
    }
    DecodedImage::bgra([dst_w, dst_h], bgra)
}

fn shrink_luma_to_bgra(src: image::GrayImage, edge: u32) -> DecodedImage {
    let (w, h) = (src.width(), src.height());
    let (dst_w, dst_h, luma) = if let Some((dst_w, dst_h)) = fitted_size(w, h, edge) {
        if let Some(resized) = resize_raw(
            w,
            h,
            src.into_raw(),
            dst_w,
            dst_h,
            fast_image_resize::PixelType::U8,
        ) {
            (dst_w, dst_h, resized)
        } else {
            return DecodedImage::rgba([0, 0], Vec::new());
        }
    } else {
        (w, h, src.into_raw())
    };
    let pixels = dst_w as usize * dst_h as usize;
    let mut bgra = vec![0u8; pixels * 4];
    for (dst, &v) in bgra.as_chunks_mut::<4>().0.iter_mut().zip(&luma) {
        dst[0] = v;
        dst[1] = v;
        dst[2] = v;
        dst[3] = 255;
    }
    DecodedImage::bgra([dst_w as usize, dst_h as usize], bgra)
}

fn resize_raw(
    src_w: u32,
    src_h: u32,
    src_buf: Vec<u8>,
    dst_w: u32,
    dst_h: u32,
    pixel_type: fast_image_resize::PixelType,
) -> Option<Vec<u8>> {
    use fast_image_resize::{FilterType, ResizeAlg, ResizeOptions, Resizer, images::Image};
    let src = Image::from_vec_u8(src_w, src_h, src_buf, pixel_type).ok()?;
    let mut dest = Image::new(dst_w, dst_h, pixel_type);
    let options = ResizeOptions::new().resize_alg(ResizeAlg::Convolution(FilterType::Bilinear));
    thread_local! {
        static RESIZER: std::cell::RefCell<Resizer> = std::cell::RefCell::new(Resizer::new());
    }
    RESIZER
        .with(|resizer| resizer.borrow_mut().resize(&src, &mut dest, &options))
        .ok()?;
    Some(dest.into_vec())
}

/// Shrink an RGBA image on this thread. SIMD stays inside the resizer and does not spawn work.
pub(super) fn shrink(src: image::RgbaImage, edge: u32) -> DecodedImage {
    let Some((dst_w, dst_h)) = fitted_size(src.width(), src.height(), edge) else {
        let size = [src.width() as usize, src.height() as usize];
        return DecodedImage::rgba(size, src.into_raw());
    };
    use fast_image_resize::{
        FilterType, IntoImageView, ResizeAlg, ResizeOptions, Resizer, images::Image,
    };
    let pixel = src
        .pixel_type()
        .unwrap_or(fast_image_resize::PixelType::U8x4);
    let mut dest = Image::new(dst_w, dst_h, pixel);
    let options = ResizeOptions::new().resize_alg(ResizeAlg::Convolution(FilterType::Bilinear));
    thread_local! {
        static RESIZER: std::cell::RefCell<Resizer> = std::cell::RefCell::new(Resizer::new());
    }
    let ok = RESIZER.with(|resizer| {
        resizer
            .borrow_mut()
            .resize(&src, &mut dest, &options)
            .is_ok()
    });
    if ok {
        return DecodedImage::rgba([dst_w as usize, dst_h as usize], dest.into_vec());
    }
    nearest(&src, dst_w, dst_h)
}

fn nearest(src: &image::RgbaImage, dst_w: u32, dst_h: u32) -> DecodedImage {
    let mut rgba = Vec::with_capacity((dst_w * dst_h * 4) as usize);
    for y in 0..dst_h {
        let sy = y * src.height() / dst_h;
        for x in 0..dst_w {
            let sx = x * src.width() / dst_w;
            rgba.extend_from_slice(&src.get_pixel(sx, sy).0);
        }
    }
    DecodedImage::rgba([dst_w as usize, dst_h as usize], rgba)
}

pub(super) fn downscale_png_read(
    reader: impl BufRead + Seek,
    edge: u32,
) -> Result<Option<DecodedImage>, super::ImagingError> {
    downscale_png(reader, edge)
}

pub(super) fn downscale_bmp_read(
    reader: impl Read + Seek,
    edge: u32,
) -> Result<Option<DecodedImage>, super::ImagingError> {
    downscale_bmp(reader, edge)
}

pub(super) fn orient(image: DecodedImage, orientation: Orientation) -> DecodedImage {
    if orientation == Orientation::NoTransforms {
        return image;
    }
    let DecodedImage {
        size: [w, h],
        mut rgba,
        order,
        frames,
        first_frame_delay_ms,
    } = image;
    if w == 0 || h == 0 || rgba.len() != w * h * 4 {
        return DecodedImage {
            size: [0, 0],
            rgba: Vec::new(),
            order,
            frames,
            first_frame_delay_ms,
        };
    }
    let (new_size, out) = match orientation {
        Orientation::NoTransforms => ([w, h], rgba),
        Orientation::FlipHorizontal => {
            for row in rgba.chunks_exact_mut(w * 4) {
                row.as_chunks_mut::<4>().0.reverse();
            }
            ([w, h], rgba)
        }
        Orientation::Rotate180 => {
            rgba.as_chunks_mut::<4>().0.reverse();
            ([w, h], rgba)
        }
        Orientation::FlipVertical => {
            flip_rows_in_place(&mut rgba, w);
            ([w, h], rgba)
        }
        Orientation::Rotate90
        | Orientation::Rotate270
        | Orientation::Rotate90FlipH
        | Orientation::Rotate270FlipH => {
            let out = transpose_tiled(&rgba, w, h, orientation);
            ([h, w], out)
        }
    };
    DecodedImage {
        size: new_size,
        rgba: out,
        order,
        frames,
        first_frame_delay_ms,
    }
}

fn flip_rows_in_place(buf: &mut [u8], width: usize) {
    let stride = width * 4;
    if stride == 0 {
        return;
    }
    let height = buf.len() / stride;
    for y in 0..height / 2 {
        let top = y * stride;
        let bot = (height - 1 - y) * stride;
        let (first, second) = buf.split_at_mut(bot);
        first[top..top + stride].swap_with_slice(&mut second[..stride]);
    }
}

/// Cache-friendly 16x16 tiled transpose for 90°/270° EXIF orientations.
fn transpose_tiled(src: &[u8], w: usize, h: usize, orientation: Orientation) -> Vec<u8> {
    const TILE: usize = 16;
    let src_px = src.as_chunks::<4>().0;
    let mut dst = vec![0u8; src.len()];
    let dst_px = dst.as_chunks_mut::<4>().0;
    let dst_w = h;
    let dst_h = w;

    for ty in (0..h).step_by(TILE) {
        let y_end = (ty + TILE).min(h);
        for tx in (0..w).step_by(TILE) {
            let x_end = (tx + TILE).min(w);
            for y in ty..y_end {
                let src_row = &src_px[y * w..];
                for (dx_off, &px) in src_row[tx..x_end].iter().enumerate() {
                    let x = tx + dx_off;
                    let (dx, dy) = match orientation {
                        Orientation::Rotate90 => (dst_w - 1 - y, x),
                        Orientation::Rotate270 => (y, dst_h - 1 - x),
                        Orientation::Rotate90FlipH => (y, x),
                        Orientation::Rotate270FlipH => (dst_w - 1 - y, dst_h - 1 - x),
                        _ => unreachable!(),
                    };
                    dst_px[dy * dst_w + dx] = px;
                }
            }
        }
    }
    dst
}

fn downscale_png(
    file: impl BufRead + Seek,
    edge: u32,
) -> Result<Option<DecodedImage>, super::ImagingError> {
    let mut decoder = png::Decoder::new(file);
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder
        .read_info()
        .map_err(|e| super::ImagingError::Message(e.to_string()))?;
    let (width, height) = reader.info().size();
    if width == 0 || height == 0 || width > MAX_SIDE || height > MAX_SIDE {
        return Err(super::ImagingError::Message(
            "image dimensions exceed limit".into(),
        ));
    }
    if reader.info().interlaced {
        return Ok(None);
    }
    let Some((dst_w, dst_h)) = fitted_size(width, height, edge) else {
        return Ok(None);
    };
    if exceeds_alloc(dst_w, dst_h, 4) {
        return Err(super::ImagingError::Message(
            "size of decoded image exceeds maximum allowed size".into(),
        ));
    }
    let (color, _) = reader.output_color_type();
    let channels = match color {
        png::ColorType::Grayscale => 1,
        png::ColorType::GrayscaleAlpha => 2,
        png::ColorType::Rgb => 3,
        png::ColorType::Rgba => 4,
        png::ColorType::Indexed => return Ok(None),
    };
    let bgra = bin_rows_png(&mut reader, width, height, dst_w, dst_h, channels)?;
    Ok(Some(DecodedImage::bgra(
        [dst_w as usize, dst_h as usize],
        bgra,
    )))
}

fn downscale_bmp(
    mut file: impl Read + Seek,
    edge: u32,
) -> Result<Option<DecodedImage>, super::ImagingError> {
    let mut header = [0u8; 54];
    if file.read_exact(&mut header).is_err() || &header[0..2] != b"BM" {
        return Ok(None);
    }
    let pixel_offset = u32::from_le_bytes(header[10..14].try_into().unwrap());
    let dib = u32::from_le_bytes(header[14..18].try_into().unwrap());
    if dib < 40 {
        return Ok(None);
    }
    let width = i32::from_le_bytes(header[18..22].try_into().unwrap());
    let height_raw = i32::from_le_bytes(header[22..26].try_into().unwrap());
    let bits = u16::from_le_bytes(header[28..30].try_into().unwrap());
    let compression = u32::from_le_bytes(header[30..34].try_into().unwrap());
    if width <= 0 || height_raw == 0 {
        return Ok(None);
    }

    let (input_bgr, force_opaque) = match (compression, bits) {
        (0, 24) => (true, true),
        (0, 32) => (true, true),
        (3, 32) => {
            let mut masks = [0u8; 16];
            if file.read_exact(&mut masks).is_err() {
                return Ok(None);
            }
            let r = u32::from_le_bytes(masks[0..4].try_into().unwrap());
            let g = u32::from_le_bytes(masks[4..8].try_into().unwrap());
            let b = u32::from_le_bytes(masks[8..12].try_into().unwrap());
            let a = if dib >= 56 {
                u32::from_le_bytes(masks[12..16].try_into().unwrap())
            } else {
                0
            };
            if r == 0x00FF_0000 && g == 0x0000_FF00 && b == 0x0000_00FF {
                (true, a != 0xFF00_0000)
            } else if r == 0x0000_00FF && g == 0x0000_FF00 && b == 0x00FF_0000 {
                (false, a != 0xFF00_0000)
            } else {
                return Ok(None);
            }
        }
        _ => return Ok(None),
    };

    let width = width as u32;
    let top_down = height_raw < 0;
    let height = height_raw.unsigned_abs();
    if width == 0 || height == 0 || width > MAX_SIDE || height > MAX_SIDE {
        return Err(super::ImagingError::Message(
            "image dimensions exceed limit".into(),
        ));
    }
    let Some((dst_w, dst_h)) = fitted_size(width, height, edge) else {
        return Ok(None);
    };
    if exceeds_alloc(dst_w, dst_h, 4) {
        return Err(super::ImagingError::Message(
            "size of decoded image exceeds maximum allowed size".into(),
        ));
    }
    let channels = (bits / 8) as usize;
    let stride = (width as usize * channels).div_ceil(4) * 4;
    let row_bytes = width as usize * channels;
    let mut stored = vec![0u8; stride];
    let mut binner = super::row_binner::RowBinner::with_layout(
        width,
        height,
        dst_w,
        dst_h,
        channels,
        input_bgr,
        force_opaque,
    );
    // Single seek to pixel data, then sequential reads so BufReader never flushes per row.
    file.seek(SeekFrom::Start(u64::from(pixel_offset)))
        .map_err(|e| super::ImagingError::Message(e.to_string()))?;
    for file_row in 0..height {
        binner.begin_row(file_row);
        file.read_exact(&mut stored)
            .map_err(|e| super::ImagingError::Message(e.to_string()))?;
        binner.push_row(&stored[..row_bytes]);
    }
    let mut bgra = binner.finish()?;
    if !top_down {
        flip_rows_in_place(&mut bgra, dst_w as usize);
    }
    Ok(Some(DecodedImage::bgra(
        [dst_w as usize, dst_h as usize],
        bgra,
    )))
}

#[cfg(test)]
mod tests {
    use super::fitted_size;

    #[test]
    fn fitted_size_preserves_aspect_and_clamps_to_edge() {
        assert_eq!(fitted_size(1000, 500, 200), Some((200, 100)));
        assert_eq!(fitted_size(500, 1000, 200), Some((100, 200)));
        assert_eq!(fitted_size(100, 50, 200), None);
    }

    #[test]
    fn row_binner_averages_uniform_bgra() {
        let mut binner = crate::imaging::row_binner::RowBinner::new(4, 4, 2, 2, 4);
        let row = [10u8, 20, 30, 255].repeat(4);
        for y in 0..4 {
            binner.begin_row(y);
            binner.push_row(&row);
        }
        let out = binner.finish().unwrap();
        assert_eq!(out.len(), 2 * 2 * 4);
        assert_eq!(&out[0..4], &[30, 20, 10, 255]);
    }

    #[test]
    fn row_binner_premultiplies_alpha_to_avoid_dark_fringing() {
        let mut binner = crate::imaging::row_binner::RowBinner::new(2, 2, 1, 1, 4);
        // One opaque red pixel + three fully transparent black pixels.
        let row0 = [255u8, 0, 0, 255, 0, 0, 0, 0];
        let row1 = [0u8, 0, 0, 0, 0, 0, 0, 0];
        binner.begin_row(0);
        binner.push_row(&row0);
        binner.begin_row(1);
        binner.push_row(&row1);
        let out = binner.finish().unwrap();
        // BGRA: pure red (B=0, G=0, R=255) with averaged alpha (255 / 4 = 63), not darkened red.
        assert_eq!(out, vec![0, 0, 255, 63]);
    }

    #[test]
    fn orient_matches_dynamic_image_for_all_orientations() {
        let (w, h) = (37u32, 23u32);
        let src = image::RgbaImage::from_fn(w, h, |x, y| {
            image::Rgba([(x * 7) as u8, (y * 11) as u8, ((x + y) * 3) as u8, 255])
        });
        let all = [
            super::Orientation::NoTransforms,
            super::Orientation::FlipHorizontal,
            super::Orientation::Rotate180,
            super::Orientation::FlipVertical,
            super::Orientation::Rotate90FlipH,
            super::Orientation::Rotate90,
            super::Orientation::Rotate270FlipH,
            super::Orientation::Rotate270,
        ];
        for orientation in all {
            let mut expected = super::DynamicImage::ImageRgba8(src.clone());
            expected.apply_orientation(orientation);
            let expected = expected.into_rgba8();
            let actual = super::orient(
                super::DecodedImage::rgba([w as usize, h as usize], src.clone().into_raw()),
                orientation,
            );
            assert_eq!(
                actual.size,
                [expected.width() as usize, expected.height() as usize],
                "size mismatch for {orientation:?}"
            );
            assert_eq!(
                actual.rgba,
                expected.into_raw(),
                "pixel mismatch for {orientation:?}"
            );
        }
    }

    #[test]
    fn downscale_bmp_handles_bitfields_32bit_and_bottom_up() {
        let img = image::RgbaImage::from_fn(64, 32, |_x, y| {
            if y < 16 {
                image::Rgba([200, 40, 20, 255])
            } else {
                image::Rgba([20, 40, 200, 255])
            }
        });
        let mut encoded = Vec::new();
        img.write_to(
            &mut std::io::Cursor::new(&mut encoded),
            image::ImageFormat::Bmp,
        )
        .unwrap();
        let scaled = super::downscale_bmp_read(std::io::Cursor::new(&encoded), 16)
            .unwrap()
            .expect("BI_BITFIELDS 32-bit BMP should use RowBinner fast path");
        assert_eq!(scaled.size, [16, 8]);
        // Top half (BGRA): R=200, G=40, B=20 -> [20, 40, 200, 255]
        assert_eq!(&scaled.rgba[0..4], &[20, 40, 200, 255]);
        // Bottom half (BGRA): R=20, G=40, B=200 -> [200, 40, 20, 255]
        let last = scaled.rgba.len() - 4;
        assert_eq!(&scaled.rgba[last..], &[200, 40, 20, 255]);
    }
}
