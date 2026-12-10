use crate::{
    application::{
        loading::{ImageRequest, ImageResult},
        ports::{BackgroundEvent, BackgroundPort},
    },
    domain::image::ImageList,
};
use std::{
    collections::VecDeque,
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
    closed: bool,
}

pub(crate) struct WorkerBackend {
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
        let queue = Arc::new((
            Mutex::new(Queue {
                requests: VecDeque::new(),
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
                    q.requests.pop_front().unwrap()
                };
                if request.generation != token.load(Ordering::Relaxed) {
                    continue;
                }
                let result = super::cache::load(&request.path, request.edge, &cache);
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
    fn open_root(&mut self, id: u64, path: PathBuf) {
        self.spawn(move || BackgroundEvent::Root {
            id,
            result: super::filesystem::open_root(path),
        });
    }
    fn pick_folder(&mut self) {
        self.spawn(|| BackgroundEvent::Picked(rfd::FileDialog::new().pick_folder()));
    }
    fn scan_folder(&mut self, epoch: u64, path: PathBuf) {
        self.spawn(move || {
            let contents = super::filesystem::scan(&path);
            BackgroundEvent::Folder {
                epoch,
                path,
                contents,
            }
        });
    }
    fn read_metadata(&mut self, generation: u64, images: ImageList) {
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
                metadata.push(super::imaging::metadata(&image.path));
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
        lock.lock().unwrap().requests = requests.into();
        wake.notify_one();
    }
    fn poll(&mut self) -> Vec<BackgroundEvent> {
        self.rx.try_iter().chain(self.image_rx.try_iter()).collect()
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
