use super::DocumentError;
use favum_application::loading::{DecodedImage, frame_long_side};
use favum_domain::image::ImageMetadata;
use hayro::{
    PixmapSettings, RenderCache, RenderSettings, hayro_interpret::InterpreterSettings,
    hayro_syntax::Pdf, render, vello_cpu::color::palette::css::WHITE,
};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    sync::{
        Arc, LazyLock, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::SystemTime,
};

pub(super) fn outline(
    path: &Path,
    cancelled: &dyn Fn() -> bool,
) -> Result<Vec<ImageMetadata>, DocumentError> {
    if cancelled() {
        return Err(DocumentError::Cancelled);
    }
    let pdf = open(path, cancelled)?;
    let mut sizes = Vec::new();
    for page in pdf.pages().iter() {
        if cancelled() {
            return Err(DocumentError::Cancelled);
        }
        let (width, height) = page.render_dimensions();
        let width = if width.is_finite() { width } else { 1.0 };
        let height = if height.is_finite() { height } else { 1.0 };
        sizes.push(ImageMetadata {
            width: width.max(1.0).round() as u32,
            height: height.max(1.0).round() as u32,
        });
    }
    if sizes.is_empty() {
        return Err(DocumentError::Pdf("file contains no images".into()));
    }
    Ok(sizes)
}

pub(super) fn decode_frame(
    path: &Path,
    frame: u32,
    frame_w: u32,
    frame_h: u32,
) -> Result<DecodedImage, DocumentError> {
    let pdf = open(path, &|| false)?;
    let page = pdf
        .pages()
        .get(frame as usize)
        .ok_or(DocumentError::NoImages)?;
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
    let rgba = pixmap.take_rgba8(hayro::vello_cpu::peniko::ImageAlphaType::Alpha);
    let needed = width
        .checked_mul(height)
        .and_then(|pixels| pixels.checked_mul(4))
        .ok_or(DocumentError::OpenFailed)?;
    if rgba.len() < needed {
        return Err(DocumentError::OpenFailed);
    }
    downsample(width as u32, height as u32, rgba, edge)
}

/// Draw at twice the requested edge for full view when that still fits in 4096, then reduce.
/// Thumbnails (<= 320px) render at 1× to avoid 4× CPU rasterization cost.
fn render_edge(edge: u32) -> u32 {
    let edge = edge.max(1);
    if edge <= 320 {
        return edge;
    }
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

fn downsample(
    width: u32,
    height: u32,
    rgba: Vec<u8>,
    edge: u32,
) -> Result<DecodedImage, DocumentError> {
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
    // Fast 1-pass 2x2 box average + RGBA->BGRA conversion for PDF 2x supersampling.
    // Avoids `fast_image_resize`'s per-output-pixel Vec<i16> allocations (w + h allocs)
    // and eliminates the subsequent RGBA->BGRA swap pass.
    if (width == dst_w * 2 || width == dst_w * 2 + 1)
        && (height == dst_h * 2 || height == dst_h * 2 + 1)
    {
        return Ok(downsample_2x_rgba_to_bgra(
            width as usize,
            height as usize,
            &rgba,
            dst_w as usize,
            dst_h as usize,
        ));
    }
    use fast_image_resize::{
        FilterType, PixelType, ResizeAlg, ResizeOptions, Resizer, images::Image,
    };
    let src = Image::from_vec_u8(width, height, rgba, PixelType::U8x4)
        .map_err(|_| DocumentError::OpenFailed)?;
    let mut dest = Image::new(dst_w, dst_h, PixelType::U8x4);
    let options = ResizeOptions::new().resize_alg(ResizeAlg::Convolution(FilterType::Box));
    thread_local! {
        static RESIZER: std::cell::RefCell<Resizer> = std::cell::RefCell::new(Resizer::new());
    }
    RESIZER
        .with(|resizer| resizer.borrow_mut().resize(&src, &mut dest, &options))
        .map_err(|_| DocumentError::OpenFailed)?;
    Ok(DecodedImage::rgba(
        [dst_w as usize, dst_h as usize],
        dest.into_vec(),
    ))
}

fn downsample_2x_rgba_to_bgra(
    src_w: usize,
    _src_h: usize,
    src: &[u8],
    dst_w: usize,
    dst_h: usize,
) -> DecodedImage {
    let mut bgra = vec![0u8; dst_w * dst_h * 4];
    let src_stride = src_w * 4;
    for dy in 0..dst_h {
        let row0 = &src[(dy * 2) * src_stride..][..dst_w * 8];
        let row1 = &src[(dy * 2 + 1) * src_stride..][..dst_w * 8];
        let dst_row = &mut bgra[dy * dst_w * 4..(dy + 1) * dst_w * 4];
        for dx in 0..dst_w {
            let sx = dx * 8;
            let p00 = &row0[sx..sx + 4];
            let p01 = &row0[sx + 4..sx + 8];
            let p10 = &row1[sx..sx + 4];
            let p11 = &row1[sx + 4..sx + 8];
            let r =
                (u32::from(p00[0]) + u32::from(p01[0]) + u32::from(p10[0]) + u32::from(p11[0]) + 2)
                    >> 2;
            let g =
                (u32::from(p00[1]) + u32::from(p01[1]) + u32::from(p10[1]) + u32::from(p11[1]) + 2)
                    >> 2;
            let b =
                (u32::from(p00[2]) + u32::from(p01[2]) + u32::from(p10[2]) + u32::from(p11[2]) + 2)
                    >> 2;
            let a =
                (u32::from(p00[3]) + u32::from(p01[3]) + u32::from(p10[3]) + u32::from(p11[3]) + 2)
                    >> 2;
            let o = dx * 4;
            dst_row[o] = b as u8;
            dst_row[o + 1] = g as u8;
            dst_row[o + 2] = r as u8;
            dst_row[o + 3] = a as u8;
        }
    }
    DecodedImage::bgra([dst_w, dst_h], bgra)
}

const MAX_PDF_BYTES: u64 = 512 * 1024 * 1024;

type CachedPdf = (PathBuf, (SystemTime, u64), Arc<Pdf>);

static PDF_CACHE: LazyLock<Mutex<Option<CachedPdf>>> = LazyLock::new(|| Mutex::new(None));
static PDF_CACHE_GEN: AtomicU64 = AtomicU64::new(0);

pub fn clear_cache() {
    PDF_CACHE_GEN.fetch_add(1, Ordering::AcqRel);
    *PDF_CACHE.lock().unwrap() = None;
}

fn open(path: &Path, cancelled: &dyn Fn() -> bool) -> Result<Arc<Pdf>, DocumentError> {
    if cancelled() {
        return Err(DocumentError::Cancelled);
    }
    let generation = PDF_CACHE_GEN.load(Ordering::Acquire);
    let meta = fs::metadata(path).map_err(|e| DocumentError::Pdf(e.to_string()))?;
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
    if cancelled() {
        return Err(DocumentError::Cancelled);
    }
    if meta.len() > MAX_PDF_BYTES {
        return Err(DocumentError::Pdf("file is too large".into()));
    }
    let file = fs::File::open(path).map_err(|e| DocumentError::Pdf(e.to_string()))?;
    let mut bytes = Vec::with_capacity(meta.len() as usize);
    let mut chunk = [0u8; 64 * 1024];
    let mut reader = file.take(MAX_PDF_BYTES.saturating_add(1));
    loop {
        if cancelled() {
            return Err(DocumentError::Cancelled);
        }
        let read = reader
            .read(&mut chunk)
            .map_err(|e| DocumentError::Pdf(e.to_string()))?;
        if read == 0 {
            break;
        }
        bytes.extend_from_slice(&chunk[..read]);
        if bytes.len() as u64 > MAX_PDF_BYTES {
            return Err(DocumentError::Pdf("file is too large".into()));
        }
    }
    if cancelled() {
        return Err(DocumentError::Cancelled);
    }
    let pdf = Arc::new(Pdf::new(bytes).map_err(|error| {
        let text = error.to_string();
        let lower = text.to_ascii_lowercase();
        if lower.contains("encrypt") || lower.contains("password") {
            DocumentError::Pdf("file is protected".into())
        } else {
            DocumentError::Pdf(format!("cannot open file ({text})"))
        }
    })?);
    if cancelled() {
        return Err(DocumentError::Cancelled);
    }
    if PDF_CACHE_GEN.load(Ordering::Acquire) == generation {
        let mut slot = PDF_CACHE.lock().unwrap();
        if PDF_CACHE_GEN.load(Ordering::Acquire) == generation {
            *slot = Some((path.to_path_buf(), stamp, Arc::clone(&pdf)));
        }
    }
    Ok(pdf)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_pdf(tag: &str, pages: usize) -> std::path::PathBuf {
        let mut objects = vec![b"1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj\n".to_vec()];
        let kids: Vec<String> = (0..pages).map(|i| format!("{} 0 R", i + 3)).collect();
        objects.push(
            format!(
                "2 0 obj<</Type/Pages/Count {pages}/Kids[{}]>>endobj\n",
                kids.join(" ")
            )
            .into_bytes(),
        );
        let content_id = pages + 3;
        for i in 0..pages {
            objects.push(
                format!(
                    "{} 0 obj<</Type/Page/Parent 2 0 R/MediaBox[0 0 100 200]/Contents {content_id} 0 R>>endobj\n",
                    i + 3
                )
                .into_bytes(),
            );
        }
        objects.push(
            format!(
                "{content_id} 0 obj<</Length 33>>stream\n0 0 0 rg 0 0 100 200 re f\nendstream\nendobj\n"
            )
            .into_bytes(),
        );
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
        let path = std::env::temp_dir().join(format!("favum-{tag}-{}.pdf", std::process::id()));
        std::fs::write(&path, body).unwrap();
        path
    }

    fn sample() -> std::path::PathBuf {
        write_pdf("page", 1)
    }

    #[test]
    fn pdf_renders_one_portrait_frame() {
        let path = sample();
        let sizes = outline(&path, &|| false).unwrap();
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

    #[test]
    fn pdf_outline_stops_when_cancelled() {
        use std::sync::atomic::AtomicUsize;

        let path = write_pdf("cancel", 3);
        let checks = AtomicUsize::new(0);
        let err = outline(&path, &|| checks.fetch_add(1, Ordering::Relaxed) >= 1).unwrap_err();
        assert_eq!(err, DocumentError::Cancelled);
        assert_eq!(checks.load(Ordering::Relaxed), 2);

        checks.store(0, Ordering::Relaxed);
        let err = outline(&path, &|| checks.fetch_add(1, Ordering::Relaxed) >= 8).unwrap_err();
        assert_eq!(err, DocumentError::Cancelled);
        assert_eq!(checks.load(Ordering::Relaxed), 9);
        std::fs::remove_file(path).unwrap();
    }
}
