use super::*;
use std::time::Duration;

fn request(name: &str) -> ImageRequest {
    ImageRequest {
        path: name.into(),
        edge: 3840,
        generation: 0,
    }
}
fn receive<T>(rx: &mpsc::Receiver<T>) -> T {
    rx.recv_timeout(Duration::from_secs(5))
        .expect("worker did not progress")
}

#[test]
fn decoding_and_unpolled_results_are_not_queued_twice() {
    let (started_tx, started_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let (done_tx, done_rx) = mpsc::channel();
    let mut worker = WorkerBackend::with_loader(
        Arc::new(move || {
            done_tx.send(()).unwrap();
        }),
        move |r| {
            started_tx.send(r.clone()).unwrap();
            receive(&release_rx);
            Ok(DecodedImage {
                size: [1, 1],
                rgba: vec![255; 4],
            })
        },
    );
    let a = request("a");
    let b = request("b");
    let c = request("c");
    worker.replace_images(vec![a.clone(), b.clone(), a.clone()]);
    assert_eq!(receive(&started_rx), a);
    for _ in 0..10 {
        worker.replace_images(vec![a.clone(), b.clone(), b.clone()]);
    }
    release_tx.send(()).unwrap();
    receive(&done_rx);
    assert_eq!(receive(&started_rx), b);
    // A has completed but the UI has not polled it; B is still decoding.
    worker.replace_images(vec![a.clone(), b.clone(), c.clone()]);
    release_tx.send(()).unwrap();
    receive(&done_rx);
    assert_eq!(receive(&started_rx), c);
    release_tx.send(()).unwrap();
    receive(&done_rx);
    worker.replace_images(vec![a, b, c]);
    assert!(worker.queue.0.lock().unwrap().requests.is_empty());
    assert_eq!(worker.poll().len(), 3);
    assert!(worker.queue.0.lock().unwrap().in_flight.is_empty());
}

#[test]
fn replacing_pending_work_preserves_latest_priority_and_allows_retry() {
    let (started_tx, started_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let (done_tx, done_rx) = mpsc::channel();
    let mut worker = WorkerBackend::with_loader(
        Arc::new(move || {
            done_tx.send(()).unwrap();
        }),
        move |r| {
            started_tx.send(r.clone()).unwrap();
            receive(&release_rx);
            Err("test failure".into())
        },
    );
    let a = request("a");
    let b = request("obsolete");
    let c = request("latest");
    worker.replace_images(vec![a.clone(), b]);
    assert_eq!(receive(&started_rx), a);
    worker.replace_images(vec![c.clone(), a.clone()]);
    release_tx.send(()).unwrap();
    receive(&done_rx);
    assert_eq!(receive(&started_rx), c);
    release_tx.send(()).unwrap();
    receive(&done_rx);
    assert_eq!(worker.poll().len(), 2);
    // Failed and discarded results can be requested again after poll.
    worker.replace_images(vec![a.clone()]);
    assert_eq!(receive(&started_rx), a);
    release_tx.send(()).unwrap();
    receive(&done_rx);
    worker.poll();
    let resized = ImageRequest {
        edge: 2048,
        generation: 1,
        ..a
    };
    worker.set_generation(1);
    worker.replace_images(vec![request("stale"), resized.clone()]);
    assert_eq!(receive(&started_rx), resized);
    release_tx.send(()).unwrap();
    receive(&done_rx);
    worker.poll();
    assert!(worker.queue.0.lock().unwrap().in_flight.is_empty());
}
