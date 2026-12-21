use hayro::{
    PixmapSettings, RenderCache, RenderSettings, hayro_interpret::InterpreterSettings,
    hayro_syntax::Pdf, render, vello_cpu::color::palette::css::WHITE,
};
use pixhive_application::loading::{DecodedImage, frame_long_side};
use pixhive_domain::image::ImageMetadata;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Arc, LazyLock, Mutex},
    time::SystemTime,
};

pub(super) fn outline(path: &Path) -> Result<Vec<ImageMetadata>, String> {
    let pdf = open(path)?;
    let mut sizes = Vec::new();
    for page in pdf.pages().iter() {
        let (width, height) = page.render_dimensions();
        let width = if width.is_finite() { width } else { 1.0 };
        let height = if height.is_finite() { height } else { 1.0 };
        sizes.push(ImageMetadata {
            width: width.max(1.0).round() as u32,
            height: height.max(1.0).round() as u32,
        });
    }
    if sizes.is_empty() {
        return Err("このファイルには画像がありません".into());
    }
    Ok(sizes)
}

pub(super) fn decode_frame(
    path: &Path,
    frame: u32,
    frame_w: u32,
    frame_h: u32,
) -> Result<DecodedImage, String> {
    let pdf = open(path)?;
    let page = pdf
        .pages()
        .get(frame as usize)
        .ok_or("このファイルには画像がありません")?;
    let (width, height) = page.render_dimensions();
    let width = if width.is_finite() { width } else { 1.0 };
    let height = if height.is_finite() { height } else { 1.0 };
    let edge = frame_long_side(
        width.max(1.0).round() as u32,
        height.max(1.0).round() as u32,
        frame_w,
        frame_h,
    );
    let scale = page_scale(width, height, render_edge(edge));
    let cache = RenderCache::new();
    let pixmap = render(
        page,
        &cache,
        &InterpreterSettings::default(),
        &RenderSettings::default(),
        &PixmapSettings {
            x_scale: scale,
            y_scale: scale,
            bg_color: WHITE,
        },
    );
    let width = pixmap.width() as usize;
    let height = pixmap.height() as usize;
    let rgba = straight_alpha(pixmap.data_as_u8_slice());
    let needed = width
        .checked_mul(height)
        .and_then(|pixels| pixels.checked_mul(4))
        .ok_or_else(|| "ファイルを開けません".to_string())?;
    if rgba.len() < needed {
        return Err("ファイルを開けません".into());
    }
    downsample(width as u32, height as u32, rgba, edge)
}

/// Draw at twice the requested edge when that still fits in 4096, then reduce.
/// A page's own point size is far below a screen, and a 1× raster stays softer than a browser.
fn render_edge(edge: u32) -> u32 {
    let edge = edge.max(1);
    let doubled = edge.saturating_mul(2);
    if doubled <= 4096 {
        doubled
    } else {
        edge.min(4096)
    }
}

fn page_scale(width: f32, height: f32, edge: u32) -> f32 {
    let long = width.max(height).max(1.0);
    (edge.max(1) as f32 / long).min(65535.0 / long)
}

fn downsample(width: u32, height: u32, rgba: Vec<u8>, edge: u32) -> Result<DecodedImage, String> {
    let long = width.max(height);
    if width == 0 || height == 0 || long <= edge {
        return Ok(DecodedImage::rgba([width as usize, height as usize], rgba));
    }
    let (dst_w, dst_h) = if width >= height {
        (
            edge,
            (u64::from(height) * u64::from(edge) / u64::from(width)).max(1) as u32,
        )
    } else {
        (
            (u64::from(width) * u64::from(edge) / u64::from(height)).max(1) as u32,
            edge,
        )
    };
    use fast_image_resize::{
        FilterType, PixelType, ResizeAlg, ResizeOptions, Resizer, images::Image,
    };
    let src = Image::from_vec_u8(width, height, rgba, PixelType::U8x4)
        .map_err(|_| "ファイルを開けません".to_string())?;
    let mut dest = Image::new(dst_w, dst_h, PixelType::U8x4);
    let mut resizer = Resizer::new();
    let options = ResizeOptions::new().resize_alg(ResizeAlg::Convolution(FilterType::Box));
    resizer
        .resize(&src, &mut dest, &options)
        .map_err(|_| "ファイルを開けません".to_string())?;
    Ok(DecodedImage::rgba(
        [dst_w as usize, dst_h as usize],
        dest.into_vec(),
    ))
}

fn straight_alpha(premultiplied: &[u8]) -> Vec<u8> {
    let mut rgba = premultiplied.to_vec();
    for pixel in rgba.as_chunks_mut::<4>().0 {
        let alpha = u32::from(pixel[3]);
        if alpha == 0 {
            pixel[..3].fill(0);
        } else if alpha < 255 {
            for channel in &mut pixel[..3] {
                *channel = (u32::from(*channel) * 255 / alpha).min(255) as u8;
            }
        }
    }
    rgba
}

const MAX_PDF_BYTES: u64 = 512 * 1024 * 1024;

type CachedPdf = (PathBuf, (SystemTime, u64), Arc<Pdf>);

static PDF_CACHE: LazyLock<Mutex<Option<CachedPdf>>> = LazyLock::new(|| Mutex::new(None));

#[expect(dead_code, reason = "helper for clearing PDF cache when tabs close")]
pub fn clear_cache() {
    *PDF_CACHE.lock().unwrap() = None;
}

fn open(path: &Path) -> Result<Arc<Pdf>, String> {
    let meta = fs::metadata(path).map_err(|e| e.to_string())?;
    let stamp = (
        meta.modified().unwrap_or(SystemTime::UNIX_EPOCH),
        meta.len(),
    );
    if let Some((cached_path, cached_stamp, pdf)) = PDF_CACHE.lock().unwrap().as_ref()
        && cached_path == path
        && *cached_stamp == stamp
    {
        return Ok(Arc::clone(pdf));
    }
    use std::io::Read;
    if meta.len() > MAX_PDF_BYTES {
        return Err("ファイルが大きすぎます".into());
    }
    let file = fs::File::open(path).map_err(|e| e.to_string())?;
    let mut bytes = Vec::new();
    file.take(MAX_PDF_BYTES.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX_PDF_BYTES {
        return Err("ファイルが大きすぎます".into());
    }
    let pdf = Arc::new(Pdf::new(bytes).map_err(|error| {
        let text = error.to_string();
        let lower = text.to_ascii_lowercase();
        if lower.contains("encrypt") || lower.contains("password") {
            "このファイルは保護されています".into()
        } else {
            format!("ファイルを開けません ({text})")
        }
    })?);
    *PDF_CACHE.lock().unwrap() = Some((path.to_path_buf(), stamp, Arc::clone(&pdf)));
    Ok(pdf)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> std::path::PathBuf {
        let objects = [
            b"1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj\n".to_vec(),
            b"2 0 obj<</Type/Pages/Count 1/Kids[3 0 R]>>endobj\n".to_vec(),
            b"3 0 obj<</Type/Page/Parent 2 0 R/MediaBox[0 0 100 200]/Contents 4 0 R>>endobj\n"
                .to_vec(),
            b"4 0 obj<</Length 33>>stream\n0 0 0 rg 0 0 100 200 re f\nendstream\nendobj\n".to_vec(),
        ];
        let mut body = b"%PDF-1.4\n".to_vec();
        let mut offsets = vec![0];
        for object in &objects {
            offsets.push(body.len());
            body.extend_from_slice(object);
        }
        let xref = body.len();
        body.extend_from_slice(format!("xref\n0 {}\n", objects.len() + 1).as_bytes());
        body.extend_from_slice(b"0000000000 65535 f \n");
        for offset in offsets.iter().skip(1) {
            body.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
        }
        body.extend_from_slice(
            format!(
                "trailer<</Size {}/Root 1 0 R>>\nstartxref\n{xref}\n%%EOF",
                objects.len() + 1
            )
            .as_bytes(),
        );
        let path = std::env::temp_dir().join(format!("pixhive-page-{}.pdf", std::process::id()));
        std::fs::write(&path, body).unwrap();
        path
    }

    #[test]
    fn pdf_renders_one_portrait_frame() {
        let path = sample();
        let sizes = outline(&path).unwrap();
        assert_eq!(sizes.len(), 1);
        assert!(sizes[0].is_portrait());
        let small = decode_frame(&path, 0, 100, 100).unwrap();
        assert!(small.size[1] >= small.size[0]);
        assert!(small.size.into_iter().max().unwrap() <= 100);
        let sharp = decode_frame(&path, 0, 400, 400).unwrap();
        let long = sharp.size.into_iter().max().unwrap();
        assert!(long > 200);
        assert!(long <= 400);
        assert_eq!(sharp.rgba.len(), sharp.size[0] * sharp.size[1] * 4);
        std::fs::remove_file(path).unwrap();
    }
}
