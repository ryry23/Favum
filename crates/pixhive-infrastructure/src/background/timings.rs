use super::super::perf;
use pixhive_application::{ids::Epoch, loading::ImageRequest, ports::BackgroundEvent};
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Instant,
};

pub(super) struct ImageTiming {
    pub(super) enqueued_at: Instant,
    pub(super) started_at: Instant,
    pub(super) done_at: Instant,
    pub(super) ahead: bool,
    pub(super) ok: bool,
}

pub(super) struct CoverTiming {
    pub(super) enqueued_at: Instant,
    pub(super) started_at: Instant,
    pub(super) done_at: Instant,
    pub(super) found: bool,
}

pub(super) type ImageTimings = Arc<Mutex<HashMap<ImageRequest, ImageTiming>>>;
pub(super) type CoverTimings = Arc<Mutex<HashMap<(Epoch, PathBuf), CoverTiming>>>;

pub(super) fn log_skipped_image(
    request: &ImageRequest,
    ahead: bool,
    enqueued_at: Instant,
    started_at: Instant,
) {
    let queue_ms = perf::ms(started_at.duration_since(enqueued_at));
    let path = perf::json_escape(&request.path.to_string_lossy());
    perf::write_line(|ts_ms| {
        format!(
            r#"{{"ts_ms":{ts_ms:.3},"kind":"image_job","ahead":{ahead},"queue_ms":{queue_ms:.3},"decode_ms":0.000,"deliver_ms":0.000,"skipped":true,"ok":false,"w":{},"h":{},"path":"{path}"}}"#,
            request.width, request.height
        )
    });
}

pub(super) fn log_poll_batch(
    poll_start: Instant,
    events: &[BackgroundEvent],
    image_timings: &ImageTimings,
    cover_timings: &CoverTimings,
) {
    let now = Instant::now();
    if !events.is_empty() {
        let mut image_timings = image_timings.lock().unwrap();
        let mut cover_timings = cover_timings.lock().unwrap();
        for event in events {
            match event {
                BackgroundEvent::Image(result) => {
                    if let Some(t) = image_timings.remove(&result.request) {
                        let queue_ms = perf::ms(t.started_at.duration_since(t.enqueued_at));
                        let decode_ms = perf::ms(t.done_at.duration_since(t.started_at));
                        let deliver_ms = perf::ms(now.saturating_duration_since(t.done_at));
                        let path = perf::json_escape(&result.request.path.to_string_lossy());
                        perf::write_line(|ts_ms| {
                            format!(
                                r#"{{"ts_ms":{ts_ms:.3},"kind":"image_job","ahead":{},"queue_ms":{queue_ms:.3},"decode_ms":{decode_ms:.3},"deliver_ms":{deliver_ms:.3},"skipped":false,"ok":{},"w":{},"h":{},"path":"{path}"}}"#,
                                t.ahead, t.ok, result.request.width, result.request.height
                            )
                        });
                    }
                }
                BackgroundEvent::Cover { epoch, path, .. } => {
                    if let Some(t) = cover_timings.remove(&(*epoch, path.clone())) {
                        let queue_ms = perf::ms(t.started_at.duration_since(t.enqueued_at));
                        let scan_ms = perf::ms(t.done_at.duration_since(t.started_at));
                        let deliver_ms = perf::ms(now.saturating_duration_since(t.done_at));
                        let escaped = perf::json_escape(&path.to_string_lossy());
                        perf::write_line(|ts_ms| {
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
    let poll_ms = perf::ms(poll_start.elapsed());
    if !events.is_empty() || poll_ms >= 1.0 {
        let count = events.len();
        perf::write_line(|ts_ms| {
            format!(
                r#"{{"ts_ms":{ts_ms:.3},"kind":"poll_batch","ms":{poll_ms:.3},"events":{count}}}"#
            )
        });
    }
}
