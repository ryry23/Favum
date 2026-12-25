use super::{Queue, timings::ImageTimings};
use favum_application::{loading::ImageRequest, ports::BackgroundEvent};
use std::{
    collections::{HashSet, VecDeque},
    sync::{Arc, Condvar, Mutex, mpsc},
    time::Instant,
};

pub(super) struct ImagePool {
    pub(super) queue: Arc<(Mutex<Queue>, Condvar)>,
    pub(super) timings: ImageTimings,
    pub(super) display_rx: Option<mpsc::Receiver<BackgroundEvent>>,
    pub(super) prefetch_rx: Option<mpsc::Receiver<BackgroundEvent>>,
}

impl ImagePool {
    pub(super) fn replace(&self, display: Vec<ImageRequest>, prefetch: Vec<ImageRequest>) {
        let (lock, wake) = &*self.queue;
        let mut queue = lock.lock().unwrap();
        let total_hint = display.len() + prefetch.len();
        let mut seen = HashSet::with_capacity(total_hint);
        let mut fresh = |requests: Vec<ImageRequest>| -> VecDeque<_> {
            requests
                .into_iter()
                .filter(|r| !queue.in_flight.contains(r) && seen.insert(r.clone()))
                .collect()
        };
        let (display, prefetch) = (fresh(display), fresh(prefetch));
        let has_work = !display.is_empty() || (!prefetch.is_empty() && !queue.prefetching);
        if crate::perf::enabled() {
            let now = Instant::now();
            queue.enqueued_at.clear();
            for req in display.iter().chain(prefetch.iter()) {
                queue.enqueued_at.insert(req.clone(), now);
            }
        }
        queue.display = display;
        queue.prefetch = prefetch;
        drop(queue);
        if has_work {
            wake.notify_all();
        }
    }

    pub(super) fn clear_in_flight(&self, events: &[BackgroundEvent]) {
        let mut queue = self.queue.0.lock().unwrap();
        for event in events {
            if let BackgroundEvent::Image(result) = event {
                queue.in_flight.remove(&result.request);
            }
        }
    }

    pub(super) fn close(&mut self) {
        let (lock, wake) = &*self.queue;
        lock.lock().unwrap().closed = true;
        wake.notify_all();
        // Drop receivers so workers blocked in sync_channel::send exit instead of deadlocking on join.
        self.display_rx.take();
        self.prefetch_rx.take();
    }
}
