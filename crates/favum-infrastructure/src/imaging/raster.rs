use super::row_binner::bin_rows_png;
use super::{MAX_SIDE, exceeds_alloc};
use favum_application::loading::DecodedImage;
use image::metadata::Orientation;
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

/// Shrink an RGB24 image directly in 3-channel space and pack into BGRA in a single pass.
pub(super) fn shrink_rgb(src: image::RgbImage, edge: u32) -> DecodedImage {
    let Some((dst_w, dst_h)) = fitted_size(src.width(), src.height(), edge) else {
        let size = [src.width() as usize, src.height() as usize];
        return DecodedImage::bgra(size, rgb_to_bgra(&src.into_raw()));
    };
    use fast_image_resize::{
        FilterType, IntoImageView, PixelType, ResizeAlg, ResizeOptions, Resizer, images::Image,
    };
    let pixel = src.pixel_type().unwrap_or(PixelType::U8x3);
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
        return DecodedImage::bgra(
            [dst_w as usize, dst_h as usize],
            rgb_to_bgra(&dest.into_vec()),
        );
    }
    let mut bgra = Vec::with_capacity((dst_w * dst_h * 4) as usize);
    for y in 0..dst_h {
        let sy = y * src.height() / dst_h;
        for x in 0..dst_w {
            let sx = x * src.width() / dst_w;
            let p = src.get_pixel(sx, sy).0;
            bgra.extend_from_slice(&[p[2], p[1], p[0], 255]);
        }
    }
    DecodedImage::bgra([dst_w as usize, dst_h as usize], bgra)
}

fn rgb_to_bgra(rgb: &[u8]) -> Vec<u8> {
    let pixels = rgb.len() / 3;
    let mut bgra = Vec::with_capacity(pixels * 4);
    for p in rgb.as_chunks::<3>().0 {
        bgra.extend_from_slice(&[p[2], p[1], p[0], 255]);
    }
    bgra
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
        size,
        rgba,
        order,
        frames,
        first_frame_delay_ms,
    } = image;
    let Some(buffer) = image::RgbaImage::from_raw(size[0] as u32, size[1] as u32, rgba) else {
        return DecodedImage {
            size: [0, 0],
            rgba: Vec::new(),
            order,
            frames,
            first_frame_delay_ms,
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
        first_frame_delay_ms,
    }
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
    if compression != 0 || (bits != 24 && bits != 32) || width <= 0 {
        return Ok(None);
    }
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
    let mut binner = super::row_binner::RowBinner::new_bmp(width, height, dst_w, dst_h, channels);
    for source_y in 0..height {
        binner.begin_row(source_y);
        let file_row = if top_down {
            source_y
        } else {
            height - 1 - source_y
        };
        file.seek(SeekFrom::Start(
            u64::from(pixel_offset) + u64::from(file_row) * stride as u64,
        ))
        .map_err(|e| super::ImagingError::Message(e.to_string()))?;
        file.read_exact(&mut stored)
            .map_err(|e| super::ImagingError::Message(e.to_string()))?;
        binner.push_row(&stored[..row_bytes]);
    }
    let bgra = binner.finish()?;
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
}
