use super::{
    ViewerCommand,
    harness::{folder, setup},
};
use std::time::{Duration, Instant};

fn percentile(sorted: &[Duration], pct: f64) -> f64 {
    let count = sorted.len();
    let idx = ((count as f64) * pct).ceil() as usize;
    sorted[idx.saturating_sub(1).min(count - 1)].as_secs_f64() * 1000.0
}

fn report_bench(name: &str, warmup: usize, mut samples: Vec<Duration>) {
    assert!(!samples.is_empty(), "{name}: no samples");
    samples.sort();
    let count = samples.len();
    let total: Duration = samples.iter().copied().sum();
    let avg_ms = total.as_secs_f64() * 1000.0 / count as f64;
    let p25_ms = percentile(&samples, 0.25);
    let p50_ms = samples[count / 2].as_secs_f64() * 1000.0;
    let p75_ms = percentile(&samples, 0.75);
    let p95_ms = percentile(&samples, 0.95);
    let max_ms = samples[count - 1].as_secs_f64() * 1000.0;
    let iqr_ms = (p75_ms - p25_ms).max(0.0);
    println!(
        "BENCH {name}: n={count} warmup={warmup} avg={avg_ms:.3}ms p50={p50_ms:.3}ms p95={p95_ms:.3}ms max={max_ms:.3}ms iqr={iqr_ms:.3}ms"
    );
}

#[test]
#[ignore]
fn bench_folder_open_2000_items() {
    let warmup = 5;
    let iters = 50;
    let mut samples = Vec::with_capacity(iters);
    for iter in 0..(warmup + iters) {
        let (mut svc, io, _saved) = setup();
        let path = format!("C:/bench/folder_{iter}");
        let epoch = io.borrow().scans.last().map(|(e, _)| *e).unwrap_or(1);
        folder(&io, epoch, &path, 2000);
        let start = Instant::now();
        svc.poll();
        let elapsed = start.elapsed();
        if iter >= warmup {
            samples.push(elapsed);
        }
    }
    report_bench("app.folder_loaded_2000_items", warmup, samples);
}

#[test]
#[ignore]
fn bench_next_image_200_steps() {
    let (mut svc, io, _saved) = setup();
    let path = "C:/bench/next_steps";
    let epoch = io.borrow().scans.last().map(|(e, _)| *e).unwrap_or(1);
    folder(&io, epoch, path, 2000);
    svc.poll();
    svc.execute(ViewerCommand::OpenItem(0));

    let warmup = 20;
    let iters = 200;
    let mut samples = Vec::with_capacity(iters);
    for iter in 0..(warmup + iters) {
        let start = Instant::now();
        svc.execute(ViewerCommand::Next);
        let elapsed = start.elapsed();
        if iter >= warmup {
            samples.push(elapsed);
        }
    }
    report_bench("app.next_image_200_steps", warmup, samples);
}
