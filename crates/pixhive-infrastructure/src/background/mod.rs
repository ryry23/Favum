use pixhive_application::{
    ids::Generation,
    loading::{DecodedImage, ImageRequest, ImageResult, PixelOrder},
    navigation::Destination,
    ports::{BackgroundEvent, BackgroundPort, MediaSnapshot, TabPreviewRequest},
};
use pixhive_domain::image::{ImageList, ImageMetadata};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    path::PathBuf,
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc,
    },
    thread,
    time::Instant,
};
type Wake = Arc<dyn Fn() + Send + Sync>;
fn decoder_count() -> usize {
    thread::available_parallelism()
        .map(|count| count.get())
        .unwrap_or(2)
        .clamp(2, 4)
}
struct ImageTiming {
    enqueued_at: Instant,
    started_at: Instant,
    done_at: Instant,
    ahead: bool,
    ok: bool,
}

struct CoverTiming {
    enqueued_at: Instant,
    started_at: Instant,
    done_at: Instant,
    found: bool,
}

struct Queue {
    display: VecDeque<ImageRequest>,
    prefetch: VecDeque<ImageRequest>,
    // Includes decoding and completed results not yet delivered by poll().
    in_flight: HashSet<ImageRequest>,
    enqueued_at: HashMap<ImageRequest, Instant>,
    // Only one decoder may run ahead, so a display request waits for at most one prefetch.
    prefetching: bool,
    closed: bool,
}
impl Queue {
    fn take(&mut self) -> Option<(ImageRequest, bool, Option<Instant>)> {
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

#[cfg(test)]
mod tests;

fn decode_scoped(
    root: &std::path::Path,
    path: &std::path::Path,
    frame: Option<u32>,
    width: u32,
    height: u32,
    animate: bool,
) -> Result<DecodedImage, String> {
    if !super::filesystem::valid(root, path) {
        return Err("画像を開けません".into());
    }
    if let Some(frame) = frame {
        super::document::decode_frame(path, frame, width, height).map_err(|e| e.to_string())
    } else if animate {
        super::imaging::decode_display(path, width, height).map_err(|e| e.to_string())
    } else {
        super::imaging::decode(path, width, height).map_err(|e| e.to_string())
    }
}
// Keep only the latest waiting hover. A running decode can finish independently.
fn preview_worker(
    tx: mpsc::Sender<BackgroundEvent>,
    wake: Wake,
    order: PixelOrder,
) -> async_channel::Sender<Option<TabPreviewRequest>> {
    let (sender, receiver) = async_channel::bounded::<Option<TabPreviewRequest>>(1);
    thread::spawn(move || {
        while let Ok(job) = receiver.recv_blocking() {
            let Some(request) = job else { continue };
            let target = request.target;
            let result = decode_scoped(
                &target.root,
                &target.path,
                target.frame,
                request.edge,
                request.edge,
                false,
            )
            .map(|image| image.in_order(order));
            if receiver.is_closed() {
                break;
            }
            if receiver.is_empty() {
                if tx
                    .send(BackgroundEvent::TabPreview {
                        id: request.id,
                        result: result
                            .map_err(|_| pixhive_application::error::ViewerError::ImageUnreadable),
                    })
                    .is_err()
                {
                    break;
                }
                wake();
            }
        }
    });
    sender
}

const COVER_WORKERS: usize = 2;

struct CoverJob {
    epoch: pixhive_application::ids::Epoch,
    root: PathBuf,
    path: PathBuf,
    enqueued_at: Option<Instant>,
}

fn cover_pool(
    tx: mpsc::Sender<BackgroundEvent>,
    wake: Wake,
    timings: Arc<Mutex<HashMap<(pixhive_application::ids::Epoch, PathBuf), CoverTiming>>>,
) -> mpsc::Sender<CoverJob> {
    let (job_tx, job_rx) = mpsc::channel::<CoverJob>();
    let rx = Arc::new(Mutex::new(job_rx));
    for _ in 0..COVER_WORKERS {
        let rx = rx.clone();
        let tx = tx.clone();
        let wake = wake.clone();
        let timings = timings.clone();
        thread::spawn(move || {
            loop {
                let Ok(job) = rx.lock().unwrap().recv() else {
                    return;
                };
                let started_at = job.enqueued_at.map(|_| Instant::now());
                let image = match super::filesystem::first_image_or_child(&job.root, &job.path) {
                    super::filesystem::CoverScan::Image(image) => Some(image),
                    super::filesystem::CoverScan::Child(child) => {
                        super::filesystem::first_direct_image(&job.root, &child)
                    }
                    super::filesystem::CoverScan::None => None,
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
        });
    }
    job_tx
}

pub struct WorkerBackend {
    preview: async_channel::Sender<Option<TabPreviewRequest>>,
    cover_tx: mpsc::Sender<CoverJob>,
    scope: Arc<Mutex<PathBuf>>,
    queue: Arc<(Mutex<Queue>, Condvar)>,
    image_timings: Arc<Mutex<HashMap<ImageRequest, ImageTiming>>>,
    cover_timings: Arc<Mutex<HashMap<(pixhive_application::ids::Epoch, PathBuf), CoverTiming>>>,
    generation: Arc<AtomicU64>,
    stopped: Arc<AtomicBool>,
    tx: mpsc::Sender<BackgroundEvent>,
    rx: mpsc::Receiver<BackgroundEvent>,
    display_rx: mpsc::Receiver<BackgroundEvent>,
    prefetch_rx: mpsc::Receiver<BackgroundEvent>,
    player: super::playback::MediaPlayer,
    wake: Wake,
}
impl WorkerBackend {
    pub fn new(wake: Wake) -> Self {
        let scope = Arc::new(Mutex::new(PathBuf::new()));
        let current = scope.clone();
        let mut backend =
            Self::with_loader(wake, PixelOrder::Bgra, decoder_count(), move |request| {
                let root = current.lock().unwrap().clone();
                decode_scoped(
                    &root,
                    &request.path,
                    request.frame,
                    request.width,
                    request.height,
                    request.frame.is_none(),
                )
            });
        backend.scope = scope;
        backend
    }
    pub(crate) fn with_loader(
        wake: Wake,
        order: PixelOrder,
        workers: usize,
        load: impl Fn(&ImageRequest) -> Result<DecodedImage, String> + Send + Sync + 'static,
    ) -> Self {
        let queue = Arc::new((
            Mutex::new(Queue {
                display: VecDeque::new(),
                prefetch: VecDeque::new(),
                in_flight: HashSet::new(),
                enqueued_at: HashMap::new(),
                prefetching: false,
                closed: false,
            }),
            Condvar::new(),
        ));
        let image_timings: Arc<Mutex<HashMap<ImageRequest, ImageTiming>>> = Default::default();
        let cover_timings: Arc<
            Mutex<HashMap<(pixhive_application::ids::Epoch, PathBuf), CoverTiming>>,
        > = Default::default();
        let generation = Arc::new(AtomicU64::new(0));
        let stopped = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::channel();
        // Separate bounds keep unpolled prefetch results from blocking display results.
        let (display_tx, display_rx) = mpsc::sync_channel(2);
        let (prefetch_tx, prefetch_rx) = mpsc::sync_channel(2);
        let load = Arc::new(load);
        for _ in 0..workers.max(1) {
            let queue = queue.clone();
            let image_timings = image_timings.clone();
            let wake = wake.clone();
            let token = generation.clone();
            let load = load.clone();
            let display_tx = display_tx.clone();
            let prefetch_tx = prefetch_tx.clone();
            thread::spawn(move || {
                loop {
                    let (request, ahead, enqueued_at) = {
                        let (lock, ready) = &*queue;
                        let mut q = lock.lock().unwrap();
                        loop {
                            if q.closed {
                                return;
                            }
                            if let Some(job) = q.take() {
                                break job;
                            }
                            q = ready.wait(q).unwrap();
                        }
                    };
                    let started_at = enqueued_at.map(|_| Instant::now());
                    let result = (request.generation.get() == token.load(Ordering::Relaxed))
                        .then(|| load(&request).map(|image| image.in_order(order)));
                    let done_at = started_at.map(|_| Instant::now());
                    if ahead || result.is_none() {
                        let mut q = queue.0.lock().unwrap();
                        q.prefetching &= !ahead;
                        if result.is_none() {
                            q.in_flight.remove(&request);
                        }
                        drop(q);
                        queue.1.notify_all();
                    }
                    let Some(result) = result else {
                        if let (Some(enqueued_at), Some(started_at)) = (enqueued_at, started_at) {
                            let queue_ms = super::perf::ms(started_at.duration_since(enqueued_at));
                            let path = super::perf::json_escape(&request.path.to_string_lossy());
                            super::perf::write_line(|ts_ms| {
                                format!(
                                    r#"{{"ts_ms":{ts_ms:.3},"kind":"image_job","ahead":{ahead},"queue_ms":{queue_ms:.3},"decode_ms":0.000,"deliver_ms":0.000,"skipped":true,"ok":false,"w":{},"h":{},"path":"{path}"}}"#,
                                    request.width, request.height
                                )
                            });
                        }
                        continue;
                    };
                    if let (Some(enqueued_at), Some(started_at), Some(done_at)) =
                        (enqueued_at, started_at, done_at)
                    {
                        image_timings.lock().unwrap().insert(
                            request.clone(),
                            ImageTiming {
                                enqueued_at,
                                started_at,
                                done_at,
                                ahead,
                                ok: result.is_ok(),
                            },
                        );
                    }
                    let tx = if ahead { &prefetch_tx } else { &display_tx };
                    if tx
                        .send(BackgroundEvent::Image(ImageResult {
                            request,
                            result: result.map_err(|_| {
                                pixhive_application::error::ViewerError::ImageUnreadable
                            }),
                        }))
                        .is_err()
                    {
                        return;
                    }
                    wake();
                }
            });
        }
        Self {
            preview: preview_worker(tx.clone(), wake.clone(), order),
            cover_tx: cover_pool(tx.clone(), wake.clone(), cover_timings.clone()),
            scope: Default::default(),
            queue,
            image_timings,
            cover_timings,
            generation,
            stopped,
            tx,
            rx,
            display_rx,
            prefetch_rx,
            player: super::playback::MediaPlayer::new(wake.clone()),
            wake,
        }
    }
    fn spawn(&self, job: impl FnOnce() -> BackgroundEvent + Send + 'static) {
        let tx = self.tx.clone();
        let wake = self.wake.clone();
        thread::spawn(move || {
            let _ = tx.send(job());
            wake();
        });
    }
}
impl BackgroundPort for WorkerBackend {
    fn request_tab_preview(&mut self, request: Option<TabPreviewRequest>) {
        let _ = self.preview.force_send(request);
    }
    fn visit(&mut self, id: pixhive_application::ids::VisitId, destination: Destination) {
        self.spawn(move || BackgroundEvent::Visited {
            id,
            result: super::filesystem::visit(destination)
                .map_err(|_| pixhive_application::error::ViewerError::FolderUnavailable),
        });
    }
    fn set_scope(&mut self, root: PathBuf) {
        *self.scope.lock().unwrap() = root;
    }
    fn open_in_explorer(&mut self, path: PathBuf) {
        let root = self.scope.lock().unwrap().clone();
        self.spawn(move || {
            BackgroundEvent::ExplorerOpened(
                super::filesystem::open_in_explorer(&root, &path).map_err(|e| {
                    pixhive_application::error::ViewerError::ExplorerUnavailable(Some(e))
                }),
            )
        });
    }
    fn pick_folder(&mut self) {
        self.spawn(|| BackgroundEvent::Picked(rfd::FileDialog::new().pick_folder()));
    }
    fn scan_folder(&mut self, epoch: pixhive_application::ids::Epoch, path: PathBuf) {
        let root = self.scope.lock().unwrap().clone();
        self.spawn(move || {
            let start = super::perf::enabled().then(Instant::now);
            let contents = super::filesystem::scan(&root, &path);
            if let Some(start) = start {
                let scan_ms = super::perf::ms(start.elapsed());
                let images = contents.images.len();
                let folders = contents.folders.len();
                let escaped = super::perf::json_escape(&path.to_string_lossy());
                super::perf::write_line(|ts_ms| {
                    format!(
                        r#"{{"ts_ms":{ts_ms:.3},"kind":"folder_scan","scan_ms":{scan_ms:.3},"images":{images},"folders":{folders},"path":"{escaped}"}}"#
                    )
                });
            }
            BackgroundEvent::Folder {
                epoch,
                path,
                contents,
            }
        });
    }
    fn scan_cover(&mut self, epoch: pixhive_application::ids::Epoch, path: PathBuf) {
        let root = self.scope.lock().unwrap().clone();
        let enqueued_at = super::perf::enabled().then(Instant::now);
        let _ = self.cover_tx.send(CoverJob {
            epoch,
            root,
            path,
            enqueued_at,
        });
    }
    fn scan_tree(&mut self, epoch: pixhive_application::ids::Epoch, path: PathBuf) {
        let root = self.scope.lock().unwrap().clone();
        self.spawn(move || {
            let start = super::perf::enabled().then(Instant::now);
            let folders = super::filesystem::child_folders(&root, &path);
            if let Some(start) = start {
                let scan_ms = super::perf::ms(start.elapsed());
                let count = folders.len();
                let escaped = super::perf::json_escape(&path.to_string_lossy());
                super::perf::write_line(|ts_ms| {
                    format!(
                        r#"{{"ts_ms":{ts_ms:.3},"kind":"tree_scan","scan_ms":{scan_ms:.3},"folders":{count},"path":"{escaped}"}}"#
                    )
                });
            }
            BackgroundEvent::Tree {
                epoch,
                path,
                folders,
            }
        });
    }
    fn read_frames(&mut self, generation: Generation, path: PathBuf) {
        let root = self.scope.lock().unwrap().clone();
        let token = self.generation.clone();
        let stopped = self.stopped.clone();
        let tx = self.tx.clone();
        let wake = self.wake.clone();
        thread::spawn(move || {
            if stopped.load(Ordering::Relaxed) || token.load(Ordering::Relaxed) != generation.get()
            {
                return;
            }
            let result = if super::filesystem::valid(&root, &path) {
                super::document::outline(&path)
                    .map_err(|e| e.to_string())
                    .map_err(|e| pixhive_application::error::ViewerError::FileUnavailable(Some(e)))
            } else {
                Err(pixhive_application::error::ViewerError::FileUnavailable(
                    None,
                ))
            };
            if token.load(Ordering::Relaxed) != generation.get() {
                return;
            }
            let _ = tx.send(BackgroundEvent::Frames {
                generation,
                path,
                result,
            });
            wake();
        });
    }
    fn read_metadata(&mut self, generation: Generation, images: ImageList) {
        let token = self.generation.clone();
        let stopped = self.stopped.clone();
        let tx = self.tx.clone();
        let wake = self.wake.clone();
        thread::spawn(move || {
            let count = images.len();
            let start = super::perf::enabled().then(Instant::now);
            let metadata = header_list(images, generation.get(), &token, &stopped);
            if let Some(start) = start {
                let ms = super::perf::ms(start.elapsed());
                let completed = metadata.is_some();
                super::perf::write_line(|ts_ms| {
                    format!(
                        r#"{{"ts_ms":{ts_ms:.3},"kind":"metadata_batch","ms":{ms:.3},"count":{count},"completed":{completed}}}"#
                    )
                });
            }
            let Some(metadata) = metadata else {
                return;
            };
            let _ = tx.send(BackgroundEvent::Metadata {
                generation,
                images: metadata,
            });
            wake();
        });
    }
    fn set_generation(&mut self, generation: Generation) {
        self.generation.store(generation.get(), Ordering::Relaxed);
    }
    fn replace_images(&mut self, display: Vec<ImageRequest>, prefetch: Vec<ImageRequest>) {
        let (lock, wake) = &*self.queue;
        let mut queue = lock.lock().unwrap();
        let mut seen = HashSet::new();
        let mut fresh = |requests: Vec<ImageRequest>| -> VecDeque<_> {
            requests
                .into_iter()
                .filter(|r| !queue.in_flight.contains(r) && seen.insert(r.clone()))
                .collect()
        };
        let (display, prefetch) = (fresh(display), fresh(prefetch));
        if super::perf::enabled() {
            let now = Instant::now();
            queue.enqueued_at.clear();
            for req in display.iter().chain(prefetch.iter()) {
                queue.enqueued_at.insert(req.clone(), now);
            }
        }
        queue.display = display;
        queue.prefetch = prefetch;
        drop(queue);
        wake.notify_all();
    }
    fn open_media(&mut self, generation: Generation, path: PathBuf) {
        let root = self.scope.lock().unwrap().clone();
        self.player.open(generation.get(), root, path);
    }
    fn play_media(&mut self) {
        self.player.play();
    }
    fn pause_media(&mut self) {
        self.player.pause();
    }
    fn seek_media(&mut self, seconds: f64) {
        self.player.seek(seconds);
    }
    fn stop_media(&mut self) {
        self.player.stop();
    }
    fn set_media_volume(&mut self, volume: f32) {
        self.player.set_volume(volume);
    }
    fn media_snapshot(&mut self) -> MediaSnapshot {
        self.player.snapshot()
    }
    fn poll(&mut self) -> Vec<BackgroundEvent> {
        let poll_start = super::perf::enabled().then(Instant::now);
        let events: Vec<_> = self
            .rx
            .try_iter()
            .chain(self.display_rx.try_iter())
            .chain(self.prefetch_rx.try_iter())
            .collect();
        let mut queue = self.queue.0.lock().unwrap();
        for event in &events {
            if let BackgroundEvent::Image(result) = event {
                queue.in_flight.remove(&result.request);
            }
        }
        drop(queue);
        if let Some(poll_start) = poll_start {
            let now = Instant::now();
            if !events.is_empty() {
                let mut image_timings = self.image_timings.lock().unwrap();
                let mut cover_timings = self.cover_timings.lock().unwrap();
                for event in &events {
                    match event {
                        BackgroundEvent::Image(result) => {
                            if let Some(t) = image_timings.remove(&result.request) {
                                let queue_ms =
                                    super::perf::ms(t.started_at.duration_since(t.enqueued_at));
                                let decode_ms =
                                    super::perf::ms(t.done_at.duration_since(t.started_at));
                                let deliver_ms =
                                    super::perf::ms(now.saturating_duration_since(t.done_at));
                                let path = super::perf::json_escape(
                                    &result.request.path.to_string_lossy(),
                                );
                                super::perf::write_line(|ts_ms| {
                                    format!(
                                        r#"{{"ts_ms":{ts_ms:.3},"kind":"image_job","ahead":{},"queue_ms":{queue_ms:.3},"decode_ms":{decode_ms:.3},"deliver_ms":{deliver_ms:.3},"skipped":false,"ok":{},"w":{},"h":{},"path":"{path}"}}"#,
                                        t.ahead, t.ok, result.request.width, result.request.height
                                    )
                                });
                            }
                        }
                        BackgroundEvent::Cover { epoch, path, .. } => {
                            if let Some(t) = cover_timings.remove(&(*epoch, path.clone())) {
                                let queue_ms =
                                    super::perf::ms(t.started_at.duration_since(t.enqueued_at));
                                let scan_ms =
                                    super::perf::ms(t.done_at.duration_since(t.started_at));
                                let deliver_ms =
                                    super::perf::ms(now.saturating_duration_since(t.done_at));
                                let escaped = super::perf::json_escape(&path.to_string_lossy());
                                super::perf::write_line(|ts_ms| {
                                    format!(
                                        r#"{{"ts_ms":{ts_ms:.3},"kind":"cover_job","queue_ms":{queue_ms:.3},"scan_ms":{scan_ms:.3},"deliver_ms":{deliver_ms:.3},"found":{},"path":"{escaped}"}}"#,
                                        t.found
                                    )
                                });
                            }
                        }
                        _ => {}
                    }
                }
            }
            let poll_ms = super::perf::ms(poll_start.elapsed());
            if !events.is_empty() || poll_ms >= 1.0 {
                let count = events.len();
                super::perf::write_line(|ts_ms| {
                    format!(
                        r#"{{"ts_ms":{ts_ms:.3},"kind":"poll_batch","ms":{poll_ms:.3},"events":{count}}}"#
                    )
                });
            }
        }
        events
    }
}
impl Drop for WorkerBackend {
    fn drop(&mut self) {
        self.preview.close();
        self.stopped.store(true, Ordering::Relaxed);
        self.player.stop();
        let (lock, wake) = &*self.queue;
        lock.lock().unwrap().closed = true;
        wake.notify_all();
    }
}

/// Folder scan already rejected links and checked the root, so each image skips canonicalize.
/// The list stays in its original order. Two threads split it; either half aborting drops the result.
fn header_list(
    mut images: ImageList,
    generation: u64,
    token: &Arc<AtomicU64>,
    stopped: &Arc<AtomicBool>,
) -> Option<Vec<ImageMetadata>> {
    let rest = images.split_off(images.len() / 2);
    let token_rest = Arc::clone(token);
    let stopped_rest = Arc::clone(stopped);
    let rest = thread::spawn(move || read_headers(rest, generation, &token_rest, &stopped_rest));
    let first = read_headers(images, generation, token, stopped);
    let second = rest.join().ok().flatten();
    let mut metadata = first?;
    metadata.extend(second?);
    Some(metadata)
}

fn read_headers(
    images: ImageList,
    generation: u64,
    token: &AtomicU64,
    stopped: &AtomicBool,
) -> Option<Vec<ImageMetadata>> {
    let mut metadata = Vec::with_capacity(images.len());
    for image in images {
        if stopped.load(Ordering::Relaxed) || token.load(Ordering::Relaxed) != generation {
            return None;
        }
        metadata.push(super::imaging::metadata(&image.path));
    }
    Some(metadata)
}
