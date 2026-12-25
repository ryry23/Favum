mod timings;
mod workers;

#[cfg(test)]
mod tests;

use favum_application::{
    ids::{Epoch, Generation, VisitId},
    loading::{DecodedImage, ImageRequest, ImageResult, PixelOrder},
    navigation::Destination,
    ports::{BackgroundEvent, BackgroundPort, MediaSnapshot, TabPreviewRequest},
};
use favum_domain::image::ImageList;
use std::{
    collections::{HashSet, VecDeque},
    path::PathBuf,
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc,
    },
    thread,
    time::Instant,
};
use timings::{CoverTimings, ImageTiming, ImageTimings, log_poll_batch, log_skipped_image};
use workers::{
    CoverJob, Queue, cover_pool, decode_scoped, decoder_count, header_list, preview_worker,
};

type Wake = Arc<dyn Fn() + Send + Sync>;

struct ImagePool {
    queue: Arc<(Mutex<Queue>, Condvar)>,
    timings: ImageTimings,
    display_rx: Option<mpsc::Receiver<BackgroundEvent>>,
    prefetch_rx: Option<mpsc::Receiver<BackgroundEvent>>,
}

impl ImagePool {
    fn replace(&self, display: Vec<ImageRequest>, prefetch: Vec<ImageRequest>) {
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

    fn clear_in_flight(&self, events: &[BackgroundEvent]) {
        let mut queue = self.queue.0.lock().unwrap();
        for event in events {
            if let BackgroundEvent::Image(result) = event {
                queue.in_flight.remove(&result.request);
            }
        }
    }

    fn close(&mut self) {
        let (lock, wake) = &*self.queue;
        lock.lock().unwrap().closed = true;
        wake.notify_all();
        // Drop receivers so workers blocked in sync_channel::send exit instead of deadlocking on join.
        self.display_rx.take();
        self.prefetch_rx.take();
    }
}

pub struct WorkerBackend {
    preview: async_channel::Sender<Option<TabPreviewRequest>>,
    cover_tx: Option<mpsc::Sender<CoverJob>>,
    scope: Arc<Mutex<PathBuf>>,
    images: ImagePool,
    cover_timings: CoverTimings,
    generation: Arc<AtomicU64>,
    stopped: Arc<AtomicBool>,
    tx: mpsc::Sender<BackgroundEvent>,
    rx: mpsc::Receiver<BackgroundEvent>,
    handles: Mutex<Vec<thread::JoinHandle<()>>>,
    player: super::playback::MediaPlayer,
    wake: Wake,
}

impl WorkerBackend {
    pub fn new(wake: Wake) -> Self {
        let scope = Arc::new(Mutex::new(PathBuf::new()));
        let current = scope.clone();
        let mut backend =
            Self::with_loader(wake, PixelOrder::Bgra, decoder_count(), move |request| {
                let root = match request.scope.as_deref() {
                    Some(scope) => scope.to_path_buf(),
                    None => current.lock().unwrap().clone(),
                };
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
        let queue = Arc::new((Mutex::new(Queue::new()), Condvar::new()));
        let image_timings: ImageTimings = Default::default();
        let cover_timings: CoverTimings = Default::default();
        let generation = Arc::new(AtomicU64::new(0));
        let stopped = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::channel();
        // Separate bounds keep unpolled prefetch results from blocking display results.
        let (display_tx, display_rx) = mpsc::sync_channel(2);
        let (prefetch_tx, prefetch_rx) = mpsc::sync_channel(2);
        let load = Arc::new(load);
        let mut handles = Vec::new();
        for _ in 0..workers.max(1) {
            let queue = queue.clone();
            let image_timings = image_timings.clone();
            let wake = wake.clone();
            let token = generation.clone();
            let load = load.clone();
            let display_tx = display_tx.clone();
            let prefetch_tx = prefetch_tx.clone();
            handles.push(thread::spawn(move || {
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
                    let result =
                        (request.generation.get() == token.load(Ordering::Relaxed)).then(|| {
                            match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                                load(&request).map(|image| image.in_order(order))
                            })) {
                                Ok(res) => res,
                                Err(_) => Err("画像の読み込み中に内部エラーが発生しました".into()),
                            }
                        });
                    let done_at = started_at.map(|_| Instant::now());
                    let Some(result) = result else {
                        let mut q = queue.0.lock().unwrap();
                        q.prefetching &= !ahead;
                        q.in_flight.remove(&request);
                        drop(q);
                        queue.1.notify_all();
                        if let (Some(enqueued_at), Some(started_at)) = (enqueued_at, started_at) {
                            log_skipped_image(&request, ahead, enqueued_at, started_at);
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
                    let send_result = tx.send(BackgroundEvent::Image(ImageResult {
                        request,
                        result: result
                            .map_err(|_| favum_application::error::ViewerError::ImageUnreadable),
                    }));
                    // Hold `prefetching` until send finishes so a full prefetch channel cannot occupy every worker.
                    if ahead {
                        let mut q = queue.0.lock().unwrap();
                        q.prefetching = false;
                        drop(q);
                        queue.1.notify_all();
                    }
                    if send_result.is_err() {
                        return;
                    }
                    wake();
                }
            }));
        }
        let (preview, preview_handle) = preview_worker(tx.clone(), wake.clone(), order);
        handles.push(preview_handle);
        let (cover_tx, cover_handles) = cover_pool(tx.clone(), wake.clone(), cover_timings.clone());
        handles.extend(cover_handles);
        Self {
            preview,
            cover_tx: Some(cover_tx),
            scope: Default::default(),
            images: ImagePool {
                queue,
                timings: image_timings,
                display_rx: Some(display_rx),
                prefetch_rx: Some(prefetch_rx),
            },
            cover_timings,
            generation,
            stopped,
            tx,
            rx,
            handles: Mutex::new(handles),
            player: super::playback::MediaPlayer::new(wake.clone()),
            wake,
        }
    }

    fn track_handle(&self, handle: thread::JoinHandle<()>) {
        let mut handles = self.handles.lock().unwrap();
        handles.retain(|h| !h.is_finished());
        handles.push(handle);
    }

    fn spawn(&self, job: impl FnOnce() -> BackgroundEvent + Send + 'static) {
        let tx = self.tx.clone();
        let wake = self.wake.clone();
        let handle = thread::spawn(move || {
            let _ = tx.send(job());
            wake();
        });
        self.track_handle(handle);
    }
}

impl BackgroundPort for WorkerBackend {
    fn request_tab_preview(&mut self, request: Option<TabPreviewRequest>) {
        let _ = self.preview.force_send(request);
    }
    fn visit(&mut self, id: VisitId, destination: Destination) {
        self.spawn(move || BackgroundEvent::Visited {
            id,
            result: super::filesystem::visit(destination)
                .map_err(|_| favum_application::error::ViewerError::FolderUnavailable),
        });
    }
    fn open_tab(&mut self, id: favum_application::ids::OpenId, destination: Destination) {
        self.spawn(move || BackgroundEvent::TabOpened {
            id,
            result: super::filesystem::visit(destination)
                .map_err(|_| favum_application::error::ViewerError::FolderUnavailable),
        });
    }
    fn set_scope(&mut self, root: PathBuf) {
        *self.scope.lock().unwrap() = root;
        super::document::clear_caches();
    }
    fn open_in_explorer(&mut self, scope: PathBuf, path: PathBuf) {
        self.spawn(move || {
            BackgroundEvent::ExplorerOpened(
                super::filesystem::open_in_explorer(&scope, &path).map_err(|e| {
                    favum_application::error::ViewerError::ExplorerUnavailable(Some(e.to_string()))
                }),
            )
        });
    }
    fn launch_executable(&mut self, scope: PathBuf, path: PathBuf) {
        self.spawn(move || {
            BackgroundEvent::ExecutableLaunched(
                super::filesystem::launch_executable(&scope, &path).map_err(|e| {
                    favum_application::error::ViewerError::ExecutableUnavailable(Some(
                        e.to_string(),
                    ))
                }),
            )
        });
    }
    fn pick_folder(&mut self) {
        // OS file dialogs can block indefinitely; do not join this thread on drop.
        let tx = self.tx.clone();
        let wake = self.wake.clone();
        thread::spawn(move || {
            let _ = tx.send(BackgroundEvent::Picked(
                rfd::FileDialog::new().pick_folder(),
            ));
            wake();
        });
    }
    fn scan_folder(&mut self, epoch: Epoch, scope: PathBuf, path: PathBuf) {
        self.spawn(move || {
            let start = super::perf::enabled().then(Instant::now);
            let contents = super::filesystem::scan(&scope, &path);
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
    fn scan_cover(&mut self, epoch: Epoch, scope: PathBuf, path: PathBuf) {
        let enqueued_at = super::perf::enabled().then(Instant::now);
        if let Some(cover_tx) = &self.cover_tx {
            let _ = cover_tx.send(CoverJob {
                epoch,
                root: scope,
                path,
                enqueued_at,
            });
        }
    }
    fn scan_tree(&mut self, epoch: Epoch, scope: PathBuf, path: PathBuf) {
        self.spawn(move || {
            let start = super::perf::enabled().then(Instant::now);
            let folders = super::filesystem::child_folders(&scope, &path);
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
    fn read_frames(&mut self, generation: Generation, scope: PathBuf, path: PathBuf) {
        let token = self.generation.clone();
        let stopped = self.stopped.clone();
        let tx = self.tx.clone();
        let wake = self.wake.clone();
        let handle = thread::spawn(move || {
            let cancelled = || {
                stopped.load(Ordering::Relaxed) || token.load(Ordering::Relaxed) != generation.get()
            };
            if cancelled() {
                return;
            }
            let result = if super::filesystem::valid(&scope, &path) {
                super::document::outline(&path, &cancelled)
                    .map_err(|e| e.to_string())
                    .map_err(|e| favum_application::error::ViewerError::FileUnavailable(Some(e)))
            } else {
                Err(favum_application::error::ViewerError::FileUnavailable(None))
            };
            if cancelled() {
                return;
            }
            let _ = tx.send(BackgroundEvent::Frames {
                generation,
                path,
                result,
            });
            wake();
        });
        self.track_handle(handle);
    }
    fn read_metadata(&mut self, generation: Generation, images: ImageList) {
        let token = self.generation.clone();
        let stopped = self.stopped.clone();
        let tx = self.tx.clone();
        let wake = self.wake.clone();
        let handle = thread::spawn(move || {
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
        self.track_handle(handle);
    }
    fn set_generation(&mut self, generation: Generation) {
        self.generation.store(generation.get(), Ordering::Relaxed);
    }
    fn replace_images(&mut self, display: Vec<ImageRequest>, prefetch: Vec<ImageRequest>) {
        // Keep ImageRequest identical to what Application stored in LoadingCoordinator::wanted.
        self.images.replace(display, prefetch);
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
            .chain(self.images.display_rx.iter().flat_map(|rx| rx.try_iter()))
            .chain(self.images.prefetch_rx.iter().flat_map(|rx| rx.try_iter()))
            .collect();
        self.images.clear_in_flight(&events);
        if let Some(poll_start) = poll_start {
            log_poll_batch(
                poll_start,
                &events,
                &self.images.timings,
                &self.cover_timings,
            );
        }
        events
    }
}

impl Drop for WorkerBackend {
    fn drop(&mut self) {
        self.preview.close();
        self.cover_tx.take();
        self.stopped.store(true, Ordering::Relaxed);
        self.player.stop();
        self.images.close();
        let handles = std::mem::take(&mut *self.handles.lock().unwrap());
        for handle in handles {
            let _ = handle.join();
        }
        super::document::clear_caches();
    }
}
