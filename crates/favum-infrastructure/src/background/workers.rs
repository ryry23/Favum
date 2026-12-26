use super::{
    Wake,
    timings::{CoverTiming, CoverTimings},
};
use favum_application::{
    ids::Epoch,
    loading::{DecodedImage, ImageRequest, PixelOrder},
    ports::{BackgroundEvent, TabPreviewRequest},
};
use favum_domain::image::ImageMetadata;
use std::{
    collections::{HashMap, HashSet, VecDeque},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc,
    },
    thread,
    time::Instant,
};

const COVER_WORKERS: usize = 2;

pub(super) fn decoder_count() -> usize {
    thread::available_parallelism()
        .map(|count| count.get())
        .unwrap_or(2)
        .clamp(2, 4)
}

pub(super) struct Queue {
    pub(super) display: VecDeque<ImageRequest>,
    pub(super) prefetch: VecDeque<ImageRequest>,
    // Includes decoding and completed results not yet delivered by poll().
    pub(super) in_flight: HashSet<ImageRequest>,
    pub(super) enqueued_at: HashMap<ImageRequest, Instant>,
    // Only one decoder may run ahead, so a display request waits for at most one prefetch.
    pub(super) prefetching: bool,
    pub(super) closed: bool,
}

impl Queue {
    pub(super) fn new() -> Self {
        Self {
            display: VecDeque::new(),
            prefetch: VecDeque::new(),
            in_flight: HashSet::new(),
            enqueued_at: HashMap::new(),
            prefetching: false,
            closed: false,
        }
    }

    pub(super) fn take(&mut self) -> Option<(ImageRequest, bool, Option<Instant>)> {
        let job = if let Some(request) = self.display.pop_front() {
            (request, false)
        } else if !self.prefetching
            && let Some(request) = self.prefetch.pop_front()
        {
            self.prefetching = true;
            (request, true)
        } else {
            return None;
        };
        let enqueued_at = self.enqueued_at.remove(&job.0);
        self.in_flight.insert(job.0.clone());
        Some((job.0, job.1, enqueued_at))
    }
}

pub(super) fn decode_scoped(
    root: &Path,
    path: &Path,
    frame: Option<u32>,
    width: u32,
    height: u32,
    animate: bool,
) -> Result<DecodedImage, String> {
    if !super::super::filesystem::valid(root, path) {
        return Err("cannot open image".into());
    }
    if let Some(frame) = frame {
        super::super::document::decode_frame(path, frame, width, height).map_err(|e| e.to_string())
    } else if super::super::exe_icon::is_executable(path) {
        super::super::exe_icon::decode_icon(path, width, height).map_err(|e| e.to_string())
    } else if favum_domain::media::is_audio(path) {
        super::super::playback::cover::decode_cover(path, width, height)
    } else if favum_domain::media::is_video(path) {
        super::super::playback::video_thumb::decode_video_thumb(path, width, height)
    } else if animate {
        super::super::imaging::decode_display(path, width, height).map_err(|e| e.to_string())
    } else {
        super::super::imaging::decode(path, width, height).map_err(|e| e.to_string())
    }
}

// Keep only the latest waiting hover. A running decode can finish independently.
pub(super) fn preview_worker(
    tx: mpsc::Sender<BackgroundEvent>,
    wake: Wake,
    order: PixelOrder,
) -> (
    async_channel::Sender<Option<TabPreviewRequest>>,
    thread::JoinHandle<()>,
) {
    let (sender, receiver) = async_channel::bounded::<Option<TabPreviewRequest>>(1);
    let handle = thread::spawn(move || {
        super::priority::lower_current_thread();
        while let Ok(job) = receiver.recv_blocking() {
            let Some(request) = job else { continue };
            let target = request.target;
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                decode_scoped(
                    &target.root,
                    &target.path,
                    target.frame,
                    request.edge,
                    request.edge,
                    false,
                )
                .map(|image| image.in_order(order))
            }))
            .unwrap_or_else(|_| Err("cannot open image".into()));
            if receiver.is_closed() {
                break;
            }
            if receiver.is_empty() {
                if tx
                    .send(BackgroundEvent::TabPreview {
                        id: request.id,
                        result: result
                            .map_err(|_| favum_application::error::ViewerError::ImageUnreadable),
                    })
                    .is_err()
                {
                    break;
                }
                wake();
            }
        }
    });
    (sender, handle)
}

pub(super) struct CoverJob {
    pub(super) epoch: Epoch,
    pub(super) root: PathBuf,
    pub(super) path: PathBuf,
    pub(super) enqueued_at: Option<Instant>,
}

pub(super) fn cover_pool(
    tx: mpsc::Sender<BackgroundEvent>,
    wake: Wake,
    timings: CoverTimings,
) -> (async_channel::Sender<CoverJob>, Vec<thread::JoinHandle<()>>) {
    let (job_tx, job_rx) = async_channel::unbounded::<CoverJob>();
    let mut handles = Vec::with_capacity(COVER_WORKERS);
    for _ in 0..COVER_WORKERS {
        let rx = job_rx.clone();
        let tx = tx.clone();
        let wake = wake.clone();
        let timings = timings.clone();
        handles.push(thread::spawn(move || {
            super::priority::lower_current_thread();
            loop {
                let Ok(job) = rx.recv_blocking() else {
                    return;
                };
                let started_at = job.enqueued_at.map(|_| Instant::now());
                let image =
                    match super::super::filesystem::first_image_or_child(&job.root, &job.path) {
                        super::super::filesystem::CoverScan::Image(image) => Some(image),
                        super::super::filesystem::CoverScan::Child(child) => {
                            super::super::filesystem::first_direct_image(&job.root, &child)
                        }
                        super::super::filesystem::CoverScan::None => None,
                    };
                if let (Some(enqueued_at), Some(started_at)) = (job.enqueued_at, started_at) {
                    timings.lock().unwrap().insert(
                        (job.epoch, job.path.clone()),
                        CoverTiming {
                            enqueued_at,
                            started_at,
                            done_at: Instant::now(),
                            found: image.is_some(),
                        },
                    );
                }
                if tx
                    .send(BackgroundEvent::Cover {
                        epoch: job.epoch,
                        path: job.path,
                        image,
                    })
                    .is_err()
                {
                    return;
                }
                wake();
            }
        }));
    }
    (job_tx, handles)
}

pub(super) struct ItemMetaJob {
    pub(super) epoch: Epoch,
    pub(super) root: PathBuf,
    pub(super) path: PathBuf,
}

pub(super) fn item_meta_pool(
    tx: mpsc::Sender<BackgroundEvent>,
    wake: Wake,
) -> (async_channel::Sender<ItemMetaJob>, thread::JoinHandle<()>) {
    let (job_tx, job_rx) = async_channel::unbounded::<ItemMetaJob>();
    let handle = thread::spawn(move || {
        super::priority::lower_current_thread();
        while let Ok(job) = job_rx.recv_blocking() {
            let meta = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                super::super::playback::audio_meta::read_item_meta(&job.root, &job.path)
            }))
            .unwrap_or_default();
            if tx
                .send(BackgroundEvent::ItemMeta {
                    epoch: job.epoch,
                    path: job.path,
                    meta,
                })
                .is_err()
            {
                return;
            }
            wake();
        }
    });
    (job_tx, handle)
}

/// Folder scan already rejected links and checked the root, so each image skips canonicalize.
/// The list stays in its original order. Two threads split it; either half aborting drops the result.
pub(crate) fn header_list(
    contents: Arc<favum_application::browsing::FolderContents>,
    generation: u64,
    token: &Arc<AtomicU64>,
    stopped: &Arc<AtomicBool>,
) -> Option<Vec<ImageMetadata>> {
    let total = contents.images.len();
    if total < 16 {
        return read_headers(&contents.images, generation, token, stopped);
    }
    let mid = total / 2;
    let contents_rest = Arc::clone(&contents);
    let token_rest = Arc::clone(token);
    let stopped_rest = Arc::clone(stopped);
    let rest = thread::spawn(move || {
        super::priority::lower_current_thread();
        read_headers(
            &contents_rest.images[mid..],
            generation,
            &token_rest,
            &stopped_rest,
        )
    });
    let first = read_headers(&contents.images[..mid], generation, token, stopped);
    let second = rest.join().ok().flatten();
    let mut metadata = first?;
    metadata.extend(second?);
    Some(metadata)
}

fn read_headers(
    images: &[favum_domain::image::Image],
    generation: u64,
    token: &AtomicU64,
    stopped: &AtomicBool,
) -> Option<Vec<ImageMetadata>> {
    let mut metadata = Vec::with_capacity(images.len());
    for image in images {
        if stopped.load(Ordering::Relaxed) || token.load(Ordering::Relaxed) != generation {
            return None;
        }
        metadata.push(super::super::imaging::metadata(&image.path));
    }
    Some(metadata)
}
