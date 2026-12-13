use crate::application::navigation::Destination;
use crate::{
    application::{
        loading::{DecodedImage, ImageRequest, ImageResult},
        ports::{BackgroundEvent, BackgroundPort},
    },
    domain::image::ImageList,
};
use std::{
    collections::{HashSet, VecDeque},
    path::PathBuf,
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc,
    },
    thread,
};
type Wake = Arc<dyn Fn() + Send + Sync>;
struct Queue {
    requests: VecDeque<ImageRequest>,
    // Includes decoding and completed results not yet delivered by poll().
    in_flight: HashSet<ImageRequest>,
    closed: bool,
}

#[cfg(test)]
mod tests;

pub(crate) struct WorkerBackend {
    scope: Arc<Mutex<PathBuf>>,
    queue: Arc<(Mutex<Queue>, Condvar)>,
    generation: Arc<AtomicU64>,
    stopped: Arc<AtomicBool>,
    tx: mpsc::Sender<BackgroundEvent>,
    rx: mpsc::Receiver<BackgroundEvent>,
    image_rx: mpsc::Receiver<BackgroundEvent>,
    wake: Wake,
}
impl WorkerBackend {
    pub fn new(cache: PathBuf, wake: Wake) -> Self {
        let scope = Arc::new(Mutex::new(PathBuf::new()));
        let current = scope.clone();
        let mut backend = Self::with_loader(wake, move |request| {
            let root = current.lock().unwrap().clone();
            if !super::filesystem::valid(&root, &request.path) {
                return Err("画像を開けません".into());
            }
            super::cache::load(&request.path, request.edge, &cache)
        });
        backend.scope = scope;
        backend
    }
    fn with_loader(
        wake: Wake,
        load: impl Fn(&ImageRequest) -> Result<DecodedImage, String> + Send + 'static,
    ) -> Self {
        let queue = Arc::new((
            Mutex::new(Queue {
                requests: VecDeque::new(),
                in_flight: HashSet::new(),
                closed: false,
            }),
            Condvar::new(),
        ));
        let generation = Arc::new(AtomicU64::new(0));
        let stopped = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::channel();
        let (image_tx, image_rx) = mpsc::sync_channel(4);
        let worker_queue = queue.clone();
        let worker_wake = wake.clone();
        let token = generation.clone();
        thread::spawn(move || {
            loop {
                let request = {
                    let (lock, ready) = &*worker_queue;
                    let mut q = lock.lock().unwrap();
                    while q.requests.is_empty() && !q.closed {
                        q = ready.wait(q).unwrap();
                    }
                    if q.closed {
                        break;
                    }
                    let request = q.requests.pop_front().unwrap();
                    q.in_flight.insert(request.clone());
                    request
                };
                if request.generation != token.load(Ordering::Relaxed) {
                    worker_queue.0.lock().unwrap().in_flight.remove(&request);
                    continue;
                }
                let result = load(&request);
                if image_tx
                    .send(BackgroundEvent::Image(ImageResult { request, result }))
                    .is_err()
                {
                    break;
                }
                worker_wake();
            }
        });
        Self {
            scope: Default::default(),
            queue,
            generation,
            stopped,
            tx,
            rx,
            image_rx,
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
    fn visit(&mut self, id: u64, destination: Destination) {
        self.spawn(move || BackgroundEvent::Visited {
            id,
            result: super::filesystem::visit(destination),
        });
    }
    fn set_scope(&mut self, root: PathBuf) {
        *self.scope.lock().unwrap() = root;
    }
    fn pick_folder(&mut self) {
        self.spawn(|| BackgroundEvent::Picked(rfd::FileDialog::new().pick_folder()));
    }
    fn scan_folder(&mut self, epoch: u64, path: PathBuf) {
        let root = self.scope.lock().unwrap().clone();
        self.spawn(move || {
            let contents = super::filesystem::scan(&root, &path);
            BackgroundEvent::Folder {
                epoch,
                path,
                contents,
            }
        });
    }
    fn read_metadata(&mut self, generation: u64, images: ImageList) {
        let root = self.scope.lock().unwrap().clone();
        let token = self.generation.clone();
        let stopped = self.stopped.clone();
        let tx = self.tx.clone();
        let wake = self.wake.clone();
        thread::spawn(move || {
            let mut metadata = Vec::with_capacity(images.len());
            for image in images {
                if stopped.load(Ordering::Relaxed) || token.load(Ordering::Relaxed) != generation {
                    return;
                }
                metadata.push(if super::filesystem::valid(&root, &image.path) {
                    super::imaging::metadata(&image.path)
                } else {
                    Default::default()
                });
            }
            let _ = tx.send(BackgroundEvent::Metadata {
                generation,
                images: metadata,
            });
            wake();
        });
    }
    fn set_generation(&mut self, generation: u64) {
        self.generation.store(generation, Ordering::Relaxed);
    }
    fn replace_images(&mut self, requests: Vec<ImageRequest>) {
        let (lock, wake) = &*self.queue;
        let mut queue = lock.lock().unwrap();
        let mut seen = HashSet::new();
        queue.requests = requests
            .into_iter()
            .filter(|r| !queue.in_flight.contains(r) && seen.insert(r.clone()))
            .collect();
        drop(queue);
        wake.notify_one();
    }
    fn poll(&mut self) -> Vec<BackgroundEvent> {
        let events: Vec<_> = self.rx.try_iter().chain(self.image_rx.try_iter()).collect();
        let mut queue = self.queue.0.lock().unwrap();
        for event in &events {
            if let BackgroundEvent::Image(result) = event {
                queue.in_flight.remove(&result.request);
            }
        }
        events
    }
}
impl Drop for WorkerBackend {
    fn drop(&mut self) {
        self.stopped.store(true, Ordering::Relaxed);
        let (lock, wake) = &*self.queue;
        lock.lock().unwrap().closed = true;
        wake.notify_one();
    }
}
