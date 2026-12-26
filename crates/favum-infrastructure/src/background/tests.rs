use super::*;
use favum_application::loading::PixelOrder;
use std::collections::HashSet;
use std::time::{Duration, Instant};

const WAIT: Duration = Duration::from_secs(5);

fn request(name: &str) -> ImageRequest {
    ImageRequest {
        path: name.into(),
        width: 3840,
        height: 3840,
        generation: favum_application::ids::Generation::new(0),
        frame: None,
        scope: None,
    }
}
#[track_caller]
fn receive<T>(rx: &mpsc::Receiver<T>) -> T {
    rx.recv_timeout(WAIT).expect("worker did not progress")
}
fn wait_until(mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + WAIT;
    while !done() {
        assert!(Instant::now() < deadline, "worker did not progress");
        thread::sleep(Duration::from_millis(1));
    }
}

/// Each decode blocks until its path is released, so tests choose the completion order.
struct Harness {
    worker: WorkerBackend,
    started: mpsc::Receiver<ImageRequest>,
    done: mpsc::Receiver<()>,
    gate: Arc<(Mutex<HashSet<PathBuf>>, Condvar)>,
}
impl Harness {
    fn new(fail: bool) -> Self {
        let (started_tx, started) = mpsc::channel();
        let (done_tx, done) = mpsc::channel();
        let gate = Arc::new((Mutex::new(HashSet::new()), Condvar::new()));
        let open = gate.clone();
        let worker = WorkerBackend::with_loader(
            Arc::new(move || {
                let _ = done_tx.send(());
            }),
            PixelOrder::Rgba,
            2,
            move |r| {
                started_tx.send(r.clone()).unwrap();
                let (lock, released) = &*open;
                let mut paths = lock.lock().unwrap();
                while !paths.remove(&r.path) {
                    paths = released.wait_timeout(paths, WAIT).unwrap().0;
                }
                if fail {
                    Err("test failure".into())
                } else {
                    Ok(DecodedImage::rgba([1, 1], vec![255; 4]))
                }
            },
        );
        Self {
            worker,
            started,
            done,
            gate,
        }
    }
    #[track_caller]
    fn started(&self, count: usize) -> HashSet<ImageRequest> {
        (0..count).map(|_| receive(&self.started)).collect()
    }
    fn idle(&self) {
        assert!(
            self.started
                .recv_timeout(Duration::from_millis(100))
                .is_err()
        );
    }
    fn open(&self, r: &ImageRequest) {
        self.gate.0.lock().unwrap().insert(r.path.clone());
        self.gate.1.notify_all();
    }
    #[track_caller]
    fn release(&self, r: &ImageRequest) {
        self.open(r);
        receive(&self.done);
    }
    fn queued(&self) -> (Vec<ImageRequest>, Vec<ImageRequest>) {
        let q = self.worker.images.queue.0.lock().unwrap();
        (
            q.display.iter().cloned().collect(),
            q.prefetch.iter().cloned().collect(),
        )
    }
}
fn set(requests: &[&ImageRequest]) -> HashSet<ImageRequest> {
    requests.iter().map(|r| (*r).clone()).collect()
}

#[test]
fn display_starts_while_prefetch_is_decoding() {
    let mut h = Harness::new(false);
    let [d, p1, p2] = ["display", "ahead1", "ahead2"].map(request);
    h.worker
        .replace_images(vec![], vec![p1.clone(), p2.clone()]);
    assert_eq!(receive(&h.started), p1);
    // The second decoder stays free for display work.
    h.idle();
    h.worker.replace_images(vec![d.clone()], vec![p2.clone()]);
    assert_eq!(receive(&h.started), d);
    h.release(&d);
    assert_eq!(h.worker.poll().len(), 1);
    h.idle();
    h.release(&p1);
    assert_eq!(receive(&h.started), p2);
    h.release(&p2);
    assert_eq!(h.worker.poll().len(), 2);
    assert!(h.worker.images.queue.0.lock().unwrap().in_flight.is_empty());
}

#[test]
fn unpolled_prefetch_results_do_not_block_display() {
    let mut h = Harness::new(false);
    let [p1, p2, p3, p4, d] = ["ahead1", "ahead2", "ahead3", "ahead4", "display"].map(request);
    h.worker
        .replace_images(vec![], vec![p1.clone(), p2.clone(), p3.clone(), p4.clone()]);
    for p in [&p1, &p2] {
        assert_eq!(&receive(&h.started), p);
        h.release(p);
    }
    assert_eq!(receive(&h.started), p3);
    // P3 finishes but cannot be sent until the UI polls; p4 must not occupy the second worker.
    h.open(&p3);
    h.idle();
    h.worker.replace_images(vec![d.clone()], vec![p4.clone()]);
    assert_eq!(receive(&h.started), d);
    h.release(&d);
    let delivered: Vec<_> = h
        .worker
        .poll()
        .into_iter()
        .filter_map(|e| match e {
            BackgroundEvent::Image(r) => Some(r.request),
            _ => None,
        })
        .collect();
    assert!(delivered.contains(&d));
    receive(&h.done);
    assert_eq!(receive(&h.started), p4);
    h.release(&p4);
    h.worker.poll();
    wait_until(|| h.worker.images.queue.0.lock().unwrap().in_flight.is_empty());
}

#[test]
fn spread_pair_decodes_in_parallel() {
    let mut h = Harness::new(false);
    let [a, b, c] = ["left", "right", "ahead"].map(request);
    h.worker
        .replace_images(vec![a.clone(), b.clone()], vec![c.clone()]);
    assert_eq!(h.started(2), set(&[&a, &b]));
    h.release(&b);
    // Prefetch waits until display work has drained.
    assert_eq!(receive(&h.started), c);
    h.release(&a);
    h.release(&c);
    assert_eq!(h.worker.poll().len(), 3);
}

#[test]
fn decoding_and_unpolled_results_are_not_queued_twice() {
    let mut h = Harness::new(false);
    let [a, b, c] = ["a", "b", "c"].map(request);
    h.worker
        .replace_images(vec![a.clone(), b.clone(), a.clone()], vec![b.clone()]);
    assert_eq!(h.started(2), set(&[&a, &b]));
    for _ in 0..10 {
        h.worker
            .replace_images(vec![a.clone(), b.clone(), c.clone()], vec![c.clone()]);
    }
    assert_eq!(h.queued(), (vec![c.clone()], vec![]));
    h.release(&a);
    assert_eq!(receive(&h.started), c);
    // A has completed but the UI has not polled it; B and C are still decoding.
    h.worker
        .replace_images(vec![a.clone()], vec![b.clone(), c.clone()]);
    assert_eq!(h.queued(), (vec![], vec![]));
    h.release(&b);
    // Two unpolled display results fill their channel; polling lets C deliver.
    assert_eq!(h.worker.poll().len(), 2);
    h.release(&c);
    assert_eq!(h.worker.poll().len(), 1);
    assert!(h.worker.images.queue.0.lock().unwrap().in_flight.is_empty());
}

#[test]
fn replacing_pending_work_preserves_latest_priority_and_allows_retry() {
    let mut h = Harness::new(true);
    let [a, b, obsolete, latest] = ["a", "b", "obsolete", "latest"].map(request);
    h.worker
        .replace_images(vec![a.clone(), b.clone(), obsolete], vec![]);
    assert_eq!(h.started(2), set(&[&a, &b]));
    h.worker
        .replace_images(vec![latest.clone(), a.clone()], vec![]);
    h.release(&a);
    assert_eq!(receive(&h.started), latest);
    h.release(&b);
    assert_eq!(h.worker.poll().len(), 2);
    h.release(&latest);
    assert_eq!(h.worker.poll().len(), 1);
    // Failed and discarded results can be requested again after poll.
    h.worker.replace_images(vec![], vec![a.clone()]);
    assert_eq!(receive(&h.started), a);
    h.release(&a);
    h.worker.poll();
    let resized = ImageRequest {
        width: 2048,
        height: 2048,
        generation: favum_application::ids::Generation::new(1),
        ..a
    };
    h.worker
        .set_generation(favum_application::ids::Generation::new(1));
    h.worker.replace_images(
        vec![request("stale")],
        vec![request("stale-ahead"), resized.clone()],
    );
    // Skipped stale prefetch must hand the prefetch slot back.
    assert_eq!(receive(&h.started), resized);
    h.release(&resized);
    h.worker.poll();
    wait_until(|| h.worker.images.queue.0.lock().unwrap().in_flight.is_empty());
}

#[test]
fn spread_headers_keep_source_order() {
    use favum_domain::image::Image;
    use std::sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
    };
    let base = std::env::temp_dir().join(format!("favum-headers-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    struct Temp(std::path::PathBuf);
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    let _cleanup = Temp(base.clone());
    let sizes = [(3u32, 1u32), (1, 4), (2, 2)];
    let images: Vec<_> = sizes
        .into_iter()
        .enumerate()
        .map(|(index, (width, height))| {
            let path = base.join(format!("{index}.png"));
            image::RgbImage::from_pixel(width, height, image::Rgb([0, 0, 0]))
                .save(&path)
                .unwrap();
            Image { path }
        })
        .collect();
    let contents = Arc::new(favum_application::browsing::FolderContents {
        images,
        ..Default::default()
    });
    let empty = Arc::new(favum_application::browsing::FolderContents::default());
    let token = Arc::new(AtomicU64::new(7));
    let stopped = Arc::new(AtomicBool::new(false));
    assert!(
        super::header_list(empty, 7, &token, &stopped)
            .unwrap()
            .is_empty()
    );
    let metadata = super::header_list(Arc::clone(&contents), 7, &token, &stopped).unwrap();
    assert_eq!(
        metadata
            .iter()
            .map(|item| (item.width, item.height))
            .collect::<Vec<_>>(),
        sizes
    );
    stopped.store(true, Ordering::Relaxed);
    assert!(super::header_list(Arc::clone(&contents), 7, &token, &stopped).is_none());
    stopped.store(false, Ordering::Relaxed);
    token.store(8, Ordering::Relaxed);
    assert!(super::header_list(contents, 7, &token, &stopped).is_none());
}

#[test]
fn tab_preview_checks_its_own_scope_and_does_not_use_display_queue() {
    use favum_application::ports::TabPreviewTarget;
    let workspace = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let root = std::fs::canonicalize(workspace.join("assets")).unwrap();
    let path = root.join("favum-64.png");
    let unrelated = std::fs::canonicalize(workspace.join("src")).unwrap();
    let mut worker = WorkerBackend::new(Arc::new(|| {}));
    worker.set_scope(unrelated.clone());
    for (id, scope) in [(1, root), (2, unrelated)] {
        let preview_id = favum_application::ids::PreviewId::new(id);
        worker.request_tab_preview(Some(TabPreviewRequest {
            id: preview_id,
            target: TabPreviewTarget {
                root: scope,
                path: path.clone(),
                frame: None,
            },
            edge: 256,
        }));
        let BackgroundEvent::TabPreview {
            id: returned,
            result,
        } = receive(&worker.rx)
        else {
            panic!()
        };
        assert_eq!(returned, preview_id);
        if id == 1 {
            assert_eq!(result.ok().unwrap().order, PixelOrder::Bgra);
        } else {
            assert_eq!(
                result.err(),
                Some(favum_application::error::ViewerError::ImageUnreadable)
            );
        }
    }
    assert!(worker.images.queue.0.lock().unwrap().in_flight.is_empty());
}

#[test]
fn drop_joins_decoder_threads_even_when_display_channel_is_full() {
    let (started_tx, started_rx) = mpsc::channel();
    let (done_tx, done_rx) = mpsc::channel();
    let gate = Arc::new((Mutex::new(false), Condvar::new()));
    let open = gate.clone();
    let marker = Arc::new(());
    let weak = Arc::downgrade(&marker);
    let mut worker = WorkerBackend::with_loader(
        Arc::new(move || {
            let _ = done_tx.send(());
        }),
        PixelOrder::Rgba,
        1,
        move |r| {
            let _keep = &marker;
            started_tx.send(r.path.clone()).unwrap();
            if r.path == std::path::Path::new("blocked") {
                let (lock, ready) = &*open;
                let mut released = lock.lock().unwrap();
                while !*released {
                    released = ready.wait_timeout(released, WAIT).unwrap().0;
                }
            }
            Ok(DecodedImage::rgba([1, 1], vec![255; 4]))
        },
    );
    worker.replace_images(vec![request("a"), request("b"), request("blocked")], vec![]);
    assert_eq!(receive(&started_rx), PathBuf::from("a"));
    receive(&done_rx);
    assert_eq!(receive(&started_rx), PathBuf::from("b"));
    receive(&done_rx);
    // Display channel is now full (2 unpolled results); "blocked" will wait in sync_channel::send.
    assert_eq!(receive(&started_rx), PathBuf::from("blocked"));
    *gate.0.lock().unwrap() = true;
    gate.1.notify_all();
    drop(worker);
    assert!(
        weak.upgrade().is_none(),
        "decoder thread still alive after drop"
    );
}

#[test]
fn decode_scoped_routes_audio_to_cover_decoder_even_when_animate_is_true() {
    let dir =
        std::env::temp_dir().join(format!("favum-decode-scoped-audio-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let root = std::fs::canonicalize(&dir).unwrap();
    let mp3 = root.join("track.mp3");
    std::fs::write(&mp3, b"not an image").unwrap();
    let err = match decode_scoped(&root, &mp3, None, 224, 224, true) {
        Err(err) => err,
        Ok(_) => panic!("expected missing cover error"),
    };
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(err, "cover image not found");
}
