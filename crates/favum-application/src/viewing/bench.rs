use super::{
    ViewerCommand,
    harness::{folder, setup},
};
use std::time::{Duration, Instant};

fn report_bench(name: &str, mut samples: Vec<Duration>) {
    assert!(!samples.is_empty(), "{name}: no samples");
    samples.sort();
    let count = samples.len();
    let total: Duration = samples.iter().copied().sum();
    let avg_ms = total.as_secs_f64() * 1000.0 / count as f64;
    let p50_ms = samples[count / 2].as_secs_f64() * 1000.0;
    let p95_idx = ((count as f64) * 0.95).ceil() as usize;
    let p95_ms = samples[p95_idx.saturating_sub(1).min(count - 1)].as_secs_f64() * 1000.0;
    let max_ms = samples[count - 1].as_secs_f64() * 1000.0;
    println!(
        "BENCH {name}: n={count} avg={avg_ms:.3}ms p50={p50_ms:.3}ms p95={p95_ms:.3}ms max={max_ms:.3}ms"
    );
}

#[test]
#[ignore]
fn bench_folder_open_2000_items() {
    let mut samples = Vec::with_capacity(50);
    for iter in 0..50 {
        let (mut svc, io, _saved) = setup();
        let path = format!("C:/bench/folder_{iter}");
        let epoch = io.borrow().scans.last().map(|(e, _)| *e).unwrap_or(1);
        folder(&io, epoch, &path, 2000);
        let start = Instant::now();
        svc.poll();
        samples.push(start.elapsed());
    }
    report_bench("app.folder_loaded_2000_items", samples);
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

    let mut samples = Vec::with_capacity(200);
    for _ in 0..200 {
        let start = Instant::now();
        svc.execute(ViewerCommand::Next);
        samples.push(start.elapsed());
    }
    report_bench("app.next_image_200_steps", samples);
}
