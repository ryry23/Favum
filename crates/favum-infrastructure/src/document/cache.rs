use super::{DocumentError, header, imaging, pdf};
use favum_domain::image::ImageMetadata;
use std::{
    collections::HashMap,
    fs::File,
    io::Read,
    path::{Path, PathBuf},
    sync::{
        Arc, LazyLock, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::SystemTime,
};

pub(crate) struct EpubIndex {
    pub(crate) stamp: (SystemTime, u64),
    pub(crate) frames: Arc<[String]>,
}

const MAX_INDEX_CACHE: usize = 64;
const HEADER_PROBE_BYTES: u64 = 64 * 1024;

const MAX_ZIP_POOL: usize = 4;

type CachedZip = (PathBuf, (SystemTime, u64), zip::ZipArchive<File>);

pub(crate) static ZIP_CACHE: LazyLock<Mutex<Vec<CachedZip>>> =
    LazyLock::new(|| Mutex::new(Vec::new()));
static ZIP_CACHE_GEN: AtomicU64 = AtomicU64::new(0);

pub fn clear_caches() {
    clear_zip_cache();
    pdf::clear_cache();
}

pub fn clear_zip_cache() {
    ZIP_CACHE_GEN.fetch_add(1, Ordering::AcqRel);
    ZIP_CACHE.lock().unwrap().clear();
}

pub(crate) fn with_zip<T>(
    path: &Path,
    stamp: (SystemTime, u64),
    open: impl FnOnce(&Path) -> Result<zip::ZipArchive<File>, DocumentError>,
    use_archive: impl FnOnce(&mut zip::ZipArchive<File>) -> Result<T, DocumentError>,
) -> Result<T, DocumentError> {
    let generation = ZIP_CACHE_GEN.load(Ordering::Acquire);
    let cached = {
        let mut pool = ZIP_CACHE.lock().unwrap();
        pool.iter()
            .rposition(|(cached_path, cached_stamp, _)| {
                cached_path == path && *cached_stamp == stamp
            })
            .map(|idx| pool.remove(idx))
    };
    let mut archive = match cached {
        Some((_, _, archive)) => archive,
        None => open(path)?,
    };
    let result = use_archive(&mut archive);
    if result.is_ok() && ZIP_CACHE_GEN.load(Ordering::Acquire) == generation {
        let mut pool = ZIP_CACHE.lock().unwrap();
        if ZIP_CACHE_GEN.load(Ordering::Acquire) == generation {
            pool.retain(|(cached_path, cached_stamp, _)| {
                cached_path != path || *cached_stamp == stamp
            });
            if pool.len() >= MAX_ZIP_POOL {
                pool.remove(0);
            }
            pool.push((path.to_path_buf(), stamp, archive));
        }
    }
    result
}

pub(crate) fn header_from_reader(
    reader: &mut impl Read,
    declared_size: u64,
    io_err: impl Fn(String) -> DocumentError,
) -> Result<ImageMetadata, DocumentError> {
    if declared_size > imaging::MAX_ALLOC {
        return Err(DocumentError::SizeLimitExceeded);
    }
    let mut buf = Vec::with_capacity(declared_size.min(HEADER_PROBE_BYTES) as usize);
    reader
        .take(HEADER_PROBE_BYTES)
        .read_to_end(&mut buf)
        .map_err(|e| io_err(e.to_string()))?;
    let meta = header(&buf);
    if meta.width > 0 && meta.height > 0 {
        return Ok(meta);
    }
    if (buf.len() as u64) < HEADER_PROBE_BYTES {
        return Ok(meta);
    }
    let remaining = (imaging::MAX_ALLOC + 1).saturating_sub(buf.len() as u64);
    reader
        .take(remaining)
        .read_to_end(&mut buf)
        .map_err(|e| io_err(e.to_string()))?;
    if buf.len() as u64 > imaging::MAX_ALLOC {
        return Err(DocumentError::SizeLimitExceeded);
    }
    Ok(header(&buf))
}

pub(crate) fn cache() -> &'static Mutex<HashMap<PathBuf, EpubIndex>> {
    static CACHE: LazyLock<Mutex<HashMap<PathBuf, EpubIndex>>> =
        LazyLock::new(|| Mutex::new(HashMap::new()));
    &CACHE
}

pub(crate) fn insert_cached_index(path: PathBuf, stamp: (SystemTime, u64), frames: Arc<[String]>) {
    let mut map = cache().lock().unwrap();
    if map.len() >= MAX_INDEX_CACHE
        && !map.contains_key(&path)
        && let Some(evict) = map.keys().next().cloned()
    {
        map.remove(&evict);
    }
    map.insert(path, EpubIndex { stamp, frames });
}
