use super::exceeds_alloc;
use image::metadata::Orientation;
use pixhive_application::loading::{DecodedImage, DisplayResize, ResizeFilter};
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

/// Shrink an RGBA image on this thread. SIMD stays inside the resizer and does not spawn work.
pub(super) fn shrink(src: image::RgbaImage, edge: u32) -> DecodedImage {
    shrink_with(src, edge, DisplayResize::default())
}

/// Shrink an RGBA image with optional display filter, linear RGB conversion, and light sharpening.
pub(super) fn shrink_with(src: image::RgbaImage, edge: u32, opts: DisplayResize) -> DecodedImage {
    let Some((dst_w, dst_h)) = fitted_size(src.width(), src.height(), edge) else {
        let size = [src.width() as usize, src.height() as usize];
        let mut rgba = src.into_raw();
        if opts.sharpen {
            apply_unsharp_mask(&mut rgba, size[0], size[1]);
        }
        return DecodedImage::rgba(size, rgba);
    };
    use fast_image_resize::{
        FilterType, IntoImageView, PixelType, ResizeAlg, ResizeOptions, Resizer, images::Image,
    };
    let resize_options = match opts.filter {
        ResizeFilter::Standard => None,
        ResizeFilter::Soft => {
            Some(ResizeOptions::new().resize_alg(ResizeAlg::Convolution(FilterType::Mitchell)))
        }
        ResizeFilter::Sharp => {
            Some(ResizeOptions::new().resize_alg(ResizeAlg::Convolution(FilterType::CatmullRom)))
        }
    };
    let mut resizer = Resizer::new();
    let mut out_rgba = if opts.linear_rgb {
        let (src_w, src_h) = (src.width(), src.height());
        let src_bytes = srgb_to_linear_u16_bytes(&src.into_raw());
        let Ok(src_img) = Image::from_vec_u8(src_w, src_h, src_bytes, PixelType::U16x4) else {
            return DecodedImage::rgba(
                [dst_w as usize, dst_h as usize],
                vec![0; (dst_w * dst_h * 4) as usize],
            );
        };
        let mut dest = Image::new(dst_w, dst_h, PixelType::U16x4);
        if resizer
            .resize(&src_img, &mut dest, resize_options.as_ref())
            .is_ok()
        {
            linear_u16_bytes_to_srgb(&dest.into_vec())
        } else {
            return DecodedImage::rgba(
                [dst_w as usize, dst_h as usize],
                vec![0; (dst_w * dst_h * 4) as usize],
            );
        }
    } else {
        let pixel = src.pixel_type().unwrap_or(PixelType::U8x4);
        let mut dest = Image::new(dst_w, dst_h, pixel);
        if resizer
            .resize(&src, &mut dest, resize_options.as_ref())
            .is_ok()
        {
            dest.into_vec()
        } else {
            return nearest(&src, dst_w, dst_h);
        }
    };
    if opts.sharpen {
        apply_unsharp_mask(&mut out_rgba, dst_w as usize, dst_h as usize);
    }
    DecodedImage::rgba([dst_w as usize, dst_h as usize], out_rgba)
}

fn srgb_to_linear(c: u8) -> f32 {
    let v = f32::from(c) / 255.0;
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

fn linear_to_srgb(v: f32) -> u8 {
    let v = v.clamp(0.0, 1.0);
    let s = if v <= 0.0031308 {
        v * 12.92
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    };
    (s * 255.0 + 0.5).clamp(0.0, 255.0) as u8
}

fn srgb_to_linear_u16_bytes(rgba: &[u8]) -> Vec<u8> {
    let mut lut = [0u16; 256];
    for (i, slot) in lut.iter_mut().enumerate() {
        *slot = (srgb_to_linear(i as u8) * 65535.0 + 0.5).clamp(0.0, 65535.0) as u16;
    }
    let mut out = Vec::with_capacity(rgba.len() * 2);
    for px in rgba.as_chunks::<4>().0 {
        for &c in &px[..3] {
            out.extend_from_slice(&lut[c as usize].to_ne_bytes());
        }
        let alpha = u16::from(px[3]) * 257;
        out.extend_from_slice(&alpha.to_ne_bytes());
    }
    out
}

fn linear_u16_bytes_to_srgb(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len() / 2);
    for px in bytes.as_chunks::<8>().0 {
        for ch in 0..3 {
            let v = u16::from_ne_bytes([px[ch * 2], px[ch * 2 + 1]]);
            out.push(linear_to_srgb(f32::from(v) / 65535.0));
        }
        let alpha = u16::from_ne_bytes([px[6], px[7]]);
        out.push(((u32::from(alpha) + 128) / 257).min(255) as u8);
    }
    out
}

/// Apply a lightweight 3x3 unsharp mask to RGB channels, preserving alpha.
fn apply_unsharp_mask(rgba: &mut [u8], width: usize, height: usize) {
    if width < 3 || height < 3 {
        return;
    }
    let src = rgba.to_vec();
    let amount = 0.4_f32;
    let stride = width * 4;
    for y in 1..height - 1 {
        for x in 1..width - 1 {
            let idx = y * stride + x * 4;
            for c in 0..3 {
                let center = f32::from(src[idx + c]);
                let blur = (f32::from(src[idx - stride - 4 + c])
                    + f32::from(src[idx - stride + c]) * 2.0
                    + f32::from(src[idx - stride + 4 + c])
                    + f32::from(src[idx - 4 + c]) * 2.0
                    + center * 4.0
                    + f32::from(src[idx + 4 + c]) * 2.0
                    + f32::from(src[idx + stride - 4 + c])
                    + f32::from(src[idx + stride + c]) * 2.0
                    + f32::from(src[idx + stride + 4 + c]))
                    / 16.0;
                let sharpened = center + amount * (center - blur);
                rgba[idx + c] = (sharpened + 0.5).clamp(0.0, 255.0) as u8;
            }
        }
    }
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
) -> Result<Option<DecodedImage>, String> {
    downscale_png(reader, edge)
}

pub(super) fn downscale_bmp_read(
    reader: impl Read + Seek,
    edge: u32,
) -> Result<Option<DecodedImage>, String> {
    downscale_bmp(reader, edge)
}

pub(super) fn orient(image: DecodedImage, orientation: Orientation) -> DecodedImage {
    if orientation == Orientation::NoTransforms {
        return image;
    }
    let DecodedImage {
        size,
        rgba,
        order,
        frames,
    } = image;
    let Some(buffer) = image::RgbaImage::from_raw(size[0] as u32, size[1] as u32, rgba) else {
        return DecodedImage {
            size,
            rgba: Vec::new(),
            order,
            frames,
        };
    };
    let mut oriented = image::DynamicImage::ImageRgba8(buffer);
    oriented.apply_orientation(orientation);
    let rgba = oriented.into_rgba8();
    DecodedImage {
        size: [rgba.width() as usize, rgba.height() as usize],
        rgba: rgba.into_raw(),
        order,
        frames,
    }
}

fn downscale_png(file: impl BufRead + Seek, edge: u32) -> Result<Option<DecodedImage>, String> {
    let mut decoder = png::Decoder::new(file);
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().map_err(|e| e.to_string())?;
    let (width, height) = reader.info().size();
    if reader.info().interlaced {
        return Ok(None);
    }
    let Some((dst_w, dst_h)) = fitted_size(width, height, edge) else {
        return Ok(None);
    };
    if exceeds_alloc(dst_w, dst_h, 4) {
        return Err("size of decoded image exceeds maximum allowed size".into());
    }
    let (color, _) = reader.output_color_type();
    let channels = match color {
        png::ColorType::Grayscale => 1,
        png::ColorType::GrayscaleAlpha => 2,
        png::ColorType::Rgb => 3,
        png::ColorType::Rgba => 4,
        png::ColorType::Indexed => return Ok(None),
    };
    let rgba = bin_rows(width, height, dst_w, dst_h, channels, |into| {
        let Some(next) = reader.next_row().map_err(|e| e.to_string())? else {
            return Ok(false);
        };
        let data = next.data();
        if data.len() < into.len() {
            return Err("画像を読み込めません".into());
        }
        into.copy_from_slice(&data[..into.len()]);
        Ok(true)
    })?;
    Ok(Some(DecodedImage::rgba(
        [dst_w as usize, dst_h as usize],
        rgba,
    )))
}

fn downscale_bmp(mut file: impl Read + Seek, edge: u32) -> Result<Option<DecodedImage>, String> {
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
    if compression != 0 || (bits != 24 && bits != 32) || width <= 0 {
        return Ok(None);
    }
    let width = width as u32;
    let top_down = height_raw < 0;
    let height = height_raw.unsigned_abs();
    let Some((dst_w, dst_h)) = fitted_size(width, height, edge) else {
        return Ok(None);
    };
    if exceeds_alloc(dst_w, dst_h, 4) {
        return Err("size of decoded image exceeds maximum allowed size".into());
    }
    let channels = (bits / 8) as usize;
    let stride = (width as usize * channels).div_ceil(4) * 4;
    let mut stored = vec![0u8; stride];
    let mut source_y = 0u32;
    let rgba = bin_rows(width, height, dst_w, dst_h, channels, |into| {
        let file_row = if top_down {
            source_y
        } else {
            height - 1 - source_y
        };
        source_y += 1;
        file.seek(SeekFrom::Start(
            u64::from(pixel_offset) + u64::from(file_row) * stride as u64,
        ))
        .map_err(|e| e.to_string())?;
        file.read_exact(&mut stored).map_err(|e| e.to_string())?;
        for (dst, src) in into
            .chunks_exact_mut(channels)
            .zip(stored.chunks_exact(channels))
        {
            dst[..3].copy_from_slice(&[src[2], src[1], src[0]]);
            if channels == 4 {
                dst[3] = 255;
            }
        }
        Ok(true)
    })?;
    Ok(Some(DecodedImage::rgba(
        [dst_w as usize, dst_h as usize],
        rgba,
    )))
}

/// Assign every source pixel to one destination pixel. Only one output row of sums is kept.
fn bin_rows(
    width: u32,
    height: u32,
    dst_w: u32,
    dst_h: u32,
    channels: usize,
    mut read: impl FnMut(&mut [u8]) -> Result<bool, String>,
) -> Result<Vec<u8>, String> {
    let mut row = vec![0u8; width as usize * channels];
    let mut sum = vec![0u32; dst_w as usize * 4];
    let mut count = vec![0u32; dst_w as usize];
    let mut rgba = Vec::with_capacity((dst_w * dst_h * 4) as usize);
    let mut band = 0u32;
    let flush = |sum: &mut [u32], count: &mut [u32], rgba: &mut Vec<u8>| {
        for x in 0..dst_w as usize {
            let n = count[x].max(1);
            let px = &sum[x * 4..x * 4 + 4];
            rgba.extend_from_slice(&[
                (px[0] / n) as u8,
                (px[1] / n) as u8,
                (px[2] / n) as u8,
                (px[3] / n) as u8,
            ]);
        }
        sum.fill(0);
        count.fill(0);
    };
    for y in 0..height {
        let dy = ((u64::from(y) * u64::from(dst_h)) / u64::from(height)) as u32;
        if dy != band {
            flush(&mut sum, &mut count, &mut rgba);
            band = dy;
        }
        if !read(&mut row)? {
            break;
        }
        for x in 0..width {
            let dx = (u64::from(x) * u64::from(dst_w) / u64::from(width)) as usize;
            let pixel = &row[x as usize * channels..(x as usize + 1) * channels];
            let rgba_px = match channels {
                1 => [pixel[0], pixel[0], pixel[0], 255],
                2 => [pixel[0], pixel[0], pixel[0], pixel[1]],
                3 => [pixel[0], pixel[1], pixel[2], 255],
                _ => [
                    pixel[0],
                    pixel[1],
                    pixel[2],
                    pixel.get(3).copied().unwrap_or(255),
                ],
            };
            let slot = &mut sum[dx * 4..dx * 4 + 4];
            for (acc, channel) in slot.iter_mut().zip(rgba_px) {
                *acc += u32::from(channel);
            }
            count[dx] += 1;
        }
    }
    flush(&mut sum, &mut count, &mut rgba);
    let expected = (dst_w * dst_h * 4) as usize;
    if rgba.len() != expected {
        return Err("画像を読み込めません".into());
    }
    Ok(rgba)
}
