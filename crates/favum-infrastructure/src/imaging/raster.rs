use super::{MAX_SIDE, exceeds_alloc};
use favum_application::loading::DecodedImage;
use image::metadata::Orientation;
use std::{
    fs::File,
    io::{BufRead, BufReader, Read, Seek, SeekFrom},
    path::Path,
};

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
    let mut resizer = Resizer::new();
    let options = ResizeOptions::new().resize_alg(ResizeAlg::Convolution(FilterType::Bilinear));
    if resizer.resize(&src, &mut dest, &options).is_ok() {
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

pub(super) fn downscale_file(
    path: &Path,
    format: image::ImageFormat,
    edge: u32,
    orientation: Orientation,
) -> Result<Option<DecodedImage>, super::ImagingError> {
    let scaled = match format {
        image::ImageFormat::Png => downscale_png_read(
            BufReader::with_capacity(
                64 * 1024,
                File::open(path).map_err(|e| super::ImagingError::Message(e.to_string()))?,
            ),
            edge,
        )?,
        image::ImageFormat::Bmp => downscale_bmp_read(
            BufReader::with_capacity(
                64 * 1024,
                File::open(path).map_err(|e| super::ImagingError::Message(e.to_string()))?,
            ),
            edge,
        )?,
        _ => None,
    };
    Ok(scaled.map(|image| orient(image, orientation)))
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
    let rgba = bin_rows_png(&mut reader, width, height, dst_w, dst_h, channels)?;
    Ok(Some(DecodedImage::rgba(
        [dst_w as usize, dst_h as usize],
        rgba,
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
        .map_err(|e| super::ImagingError::Message(e.to_string()))?;
        file.read_exact(&mut stored)
            .map_err(|e| super::ImagingError::Message(e.to_string()))?;
        for (dst, src) in into
            .chunks_exact_mut(channels)
            .zip(stored.chunks_exact(channels))
        {
            dst[..3].copy_from_slice(&[src[2], src[1], src[0]]);
            if channels == 4 {
                // BI_RGB 32-bit BMP treats the 4th byte as reserved padding (often 0), so output opaque alpha.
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

struct RowBinner {
    width: u32,
    height: u32,
    dst_w: u32,
    dst_h: u32,
    channels: usize,
    run_lens: Vec<usize>,
    sum: Vec<[u64; 4]>,
    rows_in_band: u64,
    rgba: Vec<u8>,
    band: u32,
}

impl RowBinner {
    fn new(width: u32, height: u32, dst_w: u32, dst_h: u32, channels: usize) -> Self {
        let mut run_lens = vec![0usize; dst_w as usize];
        for x in 0..width {
            let dx = (u64::from(x) * u64::from(dst_w) / u64::from(width)) as usize;
            run_lens[dx] += 1;
        }
        Self {
            width,
            height,
            dst_w,
            dst_h,
            channels,
            run_lens,
            sum: vec![[0u64; 4]; dst_w as usize],
            rows_in_band: 0,
            rgba: Vec::with_capacity((dst_w * dst_h * 4) as usize),
            band: 0,
        }
    }

    fn flush(&mut self) {
        let rows = self.rows_in_band;
        let opaque = self.channels == 1 || self.channels == 3;
        for (px, &run) in self.sum.iter_mut().zip(self.run_lens.iter()) {
            let n = (run as u64 * rows).max(1);
            let a = if opaque { 255u8 } else { (px[3] / n) as u8 };
            self.rgba.extend_from_slice(&[
                (px[0] / n) as u8,
                (px[1] / n) as u8,
                (px[2] / n) as u8,
                a,
            ]);
            *px = [0; 4];
        }
        self.rows_in_band = 0;
    }

    fn begin_row(&mut self, y: u32) {
        let dy = ((u64::from(y) * u64::from(self.dst_h)) / u64::from(self.height)) as u32;
        if dy != self.band {
            self.flush();
            self.band = dy;
        }
    }

    fn push_row(&mut self, row: &[u8]) {
        let expected = self.width as usize * self.channels;
        let mut pixels = &row[..expected];
        self.rows_in_band += 1;
        match self.channels {
            1 => {
                for (slot, &run) in self.sum.iter_mut().zip(self.run_lens.iter()) {
                    let (chunk, rest) = pixels.split_at(run);
                    pixels = rest;
                    let mut g = 0u32;
                    for &v in chunk {
                        g += u32::from(v);
                    }
                    let g = u64::from(g);
                    slot[0] += g;
                    slot[1] += g;
                    slot[2] += g;
                }
            }
            2 => {
                for (slot, &run) in self.sum.iter_mut().zip(self.run_lens.iter()) {
                    let (chunk, rest) = pixels.split_at(run * 2);
                    pixels = rest;
                    let (mut g, mut a) = (0u32, 0u32);
                    for p in chunk.as_chunks::<2>().0 {
                        g += u32::from(p[0]);
                        a += u32::from(p[1]);
                    }
                    let g = u64::from(g);
                    slot[0] += g;
                    slot[1] += g;
                    slot[2] += g;
                    slot[3] += u64::from(a);
                }
            }
            3 => {
                for (slot, &run) in self.sum.iter_mut().zip(self.run_lens.iter()) {
                    let (chunk, rest) = pixels.split_at(run * 3);
                    pixels = rest;
                    let (mut r, mut g, mut b) = (0u32, 0u32, 0u32);
                    for p in chunk.as_chunks::<3>().0 {
                        r += u32::from(p[0]);
                        g += u32::from(p[1]);
                        b += u32::from(p[2]);
                    }
                    slot[0] += u64::from(r);
                    slot[1] += u64::from(g);
                    slot[2] += u64::from(b);
                }
            }
            _ => {
                for (slot, &run) in self.sum.iter_mut().zip(self.run_lens.iter()) {
                    let (chunk, rest) = pixels.split_at(run * 4);
                    pixels = rest;
                    let (mut r, mut g, mut b, mut a) = (0u32, 0u32, 0u32, 0u32);
                    for p in chunk.as_chunks::<4>().0 {
                        r += u32::from(p[0]);
                        g += u32::from(p[1]);
                        b += u32::from(p[2]);
                        a += u32::from(p[3]);
                    }
                    slot[0] += u64::from(r);
                    slot[1] += u64::from(g);
                    slot[2] += u64::from(b);
                    slot[3] += u64::from(a);
                }
            }
        }
    }

    fn finish(mut self) -> Result<Vec<u8>, super::ImagingError> {
        self.flush();
        let expected = (self.dst_w * self.dst_h * 4) as usize;
        if self.rgba.len() != expected {
            return Err(super::ImagingError::Message("画像を読み込めません".into()));
        }
        Ok(self.rgba)
    }
}

fn bin_rows_png<R: BufRead + Seek>(
    reader: &mut png::Reader<R>,
    width: u32,
    height: u32,
    dst_w: u32,
    dst_h: u32,
    channels: usize,
) -> Result<Vec<u8>, super::ImagingError> {
    let row_len = width as usize * channels;
    let mut binner = RowBinner::new(width, height, dst_w, dst_h, channels);
    for y in 0..height {
        binner.begin_row(y);
        let Some(next) = reader
            .next_row()
            .map_err(|e| super::ImagingError::Message(e.to_string()))?
        else {
            break;
        };
        let data = next.data();
        if data.len() < row_len {
            return Err(super::ImagingError::Message("画像を読み込めません".into()));
        }
        binner.push_row(data);
    }
    binner.finish()
}

/// Assign every source pixel to one destination pixel. Only one output row of sums is kept.
fn bin_rows(
    width: u32,
    height: u32,
    dst_w: u32,
    dst_h: u32,
    channels: usize,
    mut read: impl FnMut(&mut [u8]) -> Result<bool, super::ImagingError>,
) -> Result<Vec<u8>, super::ImagingError> {
    let mut row = vec![0u8; width as usize * channels];
    let mut binner = RowBinner::new(width, height, dst_w, dst_h, channels);
    for y in 0..height {
        binner.begin_row(y);
        if !read(&mut row)? {
            break;
        }
        binner.push_row(&row);
    }
    binner.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fitted_size_preserves_aspect_and_clamps_to_edge() {
        assert_eq!(fitted_size(1000, 500, 200), Some((200, 100)));
        assert_eq!(fitted_size(500, 1000, 200), Some((100, 200)));
        assert_eq!(fitted_size(100, 50, 200), None);
    }

    #[test]
    fn row_binner_averages_uniform_rgba() {
        let mut binner = RowBinner::new(4, 4, 2, 2, 4);
        let row = [10u8, 20, 30, 255].repeat(4);
        for y in 0..4 {
            binner.begin_row(y);
            binner.push_row(&row);
        }
        let out = binner.finish().unwrap();
        assert_eq!(out.len(), 2 * 2 * 4);
        assert_eq!(&out[0..4], &[10, 20, 30, 255]);
    }
}
