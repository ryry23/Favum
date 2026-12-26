use super::{
    ViewerCommand,
    harness::{folder, setup},
};
use crate::alloc_counter::{AllocStats, measure_alloc};
use favum_domain::viewing::DisplayMode;
use std::time::{Duration, Instant};

fn percentile_ms(sorted: &[Duration], pct: f64) -> f64 {
    let count = sorted.len();
    let idx = ((count as f64) * pct).ceil() as usize;
    sorted[idx.saturating_sub(1).min(count - 1)].as_secs_f64() * 1000.0
}

fn report_bench(name: &str, warmup: usize, mut samples: Vec<Duration>, alloc: AllocStats) {
    assert!(!samples.is_empty(), "{name}: no samples");
    samples.sort();
    let count = samples.len();
    let total: Duration = samples.iter().copied().sum();
    let avg_ms = total.as_secs_f64() * 1000.0 / count as f64;
    let p25_ms = percentile_ms(&samples, 0.25);
    let p50_ms = samples[count / 2].as_secs_f64() * 1000.0;
    let p75_ms = percentile_ms(&samples, 0.75);
    let p95_ms = percentile_ms(&samples, 0.95);
    let max_ms = samples[count - 1].as_secs_f64() * 1000.0;
    let iqr_ms = (p75_ms - p25_ms).max(0.0);
    println!(
        "BENCH {name}: n={count} warmup={warmup} avg={avg_ms:.4}ms p50={p50_ms:.4}ms p95={p95_ms:.4}ms max={max_ms:.4}ms iqr={iqr_ms:.4}ms allocs={} alloc_kb={:.1}KB peak_kb={:.1}KB",
        alloc.allocs,
        alloc.alloc_kb(),
        alloc.peak_kb()
    );
}

fn report_batch_bench(
    name: &str,
    warmup: usize,
    batch: usize,
    mut batch_samples: Vec<Duration>,
    batch_alloc: AllocStats,
) {
    assert!(!batch_samples.is_empty(), "{name}: no samples");
    batch_samples.sort();
    let count = batch_samples.len();
    let per_op = |d: Duration| d.as_secs_f64() * 1000.0 / batch as f64;
    let total: Duration = batch_samples.iter().copied().sum();
    let avg_ms = total.as_secs_f64() * 1000.0 / (count * batch) as f64;
    let p25_ms = percentile_ms(&batch_samples, 0.25) / batch as f64;
    let p50_ms = per_op(batch_samples[count / 2]);
    let p75_ms = percentile_ms(&batch_samples, 0.75) / batch as f64;
    let p95_ms = percentile_ms(&batch_samples, 0.95) / batch as f64;
    let max_ms = per_op(batch_samples[count - 1]);
    let iqr_ms = (p75_ms - p25_ms).max(0.0);
    let ns_op = p50_ms * 1_000_000.0;
    let allocs_per_op = batch_alloc.allocs / batch.max(1);
    let alloc_kb = batch_alloc.alloc_kb() / batch.max(1) as f64;
    println!(
        "BENCH {name}: n={count} batch={batch} warmup={warmup} avg={avg_ms:.5}ms p50={p50_ms:.5}ms p95={p95_ms:.5}ms max={max_ms:.5}ms iqr={iqr_ms:.5}ms ns_op={ns_op:.1}ns allocs={allocs_per_op} alloc_kb={alloc_kb:.2}KB"
    );
}

fn setup_multi_tab(
    tabs: usize,
    images_per_tab: usize,
) -> (
    super::ViewerService,
    std::rc::Rc<std::cell::RefCell<super::harness::FakeIo>>,
) {
    let (mut svc, io, _saved) = setup();
    let first_epoch = io.borrow().scans.last().map(|(e, _)| *e).unwrap_or(1);
    folder(&io, first_epoch, "C:/bench/tab_00", images_per_tab);
    svc.poll();
    for i in 1..tabs {
        svc.execute(ViewerCommand::NewHomeTab);
        let path = format!("C:/bench/tab_{i:02}");
        svc.execute(ViewerCommand::OpenFolder(path.clone().into()));
        let epoch = io.borrow().scans.last().map(|(e, _)| *e).unwrap_or(1);
        folder(&io, epoch, &path, images_per_tab);
        svc.poll();
    }
    (svc, io)
}

#[test]
#[ignore]
fn bench_folder_open_2000_items() {
    let warmup = 5;
    let iters = 50;
    let mut samples = Vec::with_capacity(iters);
    let mut alloc = AllocStats::default();
    for iter in 0..(warmup + iters) {
        let (mut svc, io, _saved) = setup();
        let path = format!("C:/bench/folder_{iter}");
        let epoch = io.borrow().scans.last().map(|(e, _)| *e).unwrap_or(1);
        folder(&io, epoch, &path, 2000);
        if iter == warmup {
            let (_, stats) = measure_alloc(|| svc.poll());
            alloc = stats;
        } else {
            let start = Instant::now();
            svc.poll();
            let elapsed = start.elapsed();
            if iter > warmup {
                samples.push(elapsed);
            }
        }
    }
    report_bench("app.folder_loaded_2000_items", warmup, samples, alloc);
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

    let warmup = 10;
    let batches = 50;
    let batch = 200;
    for _ in 0..warmup {
        for _ in 0..batch {
            svc.execute(ViewerCommand::Next);
        }
    }
    let (_, alloc) = measure_alloc(|| {
        for _ in 0..batch {
            svc.execute(ViewerCommand::Next);
        }
    });
    let mut samples = Vec::with_capacity(batches);
    for _ in 0..batches {
        let start = Instant::now();
        for _ in 0..batch {
            svc.execute(ViewerCommand::Next);
        }
        samples.push(start.elapsed());
    }
    report_batch_bench("app.next_image_200_steps", warmup, batch, samples, alloc);
}

#[test]
#[ignore]
fn bench_multi_tab_20_switch() {
    let tabs = 20;
    let (mut svc, _io) = setup_multi_tab(tabs, 500);
    let warmup = 10;
    let batches = 40;
    let batch = 20;

    for _ in 0..warmup {
        for idx in 0..batch {
            svc.execute(ViewerCommand::SelectTab(idx % tabs));
        }
    }
    let (_, alloc) = measure_alloc(|| {
        for idx in 0..batch {
            svc.execute(ViewerCommand::SelectTab(idx % tabs));
        }
    });
    let mut samples = Vec::with_capacity(batches);
    for _ in 0..batches {
        let start = Instant::now();
        for idx in 0..batch {
            svc.execute(ViewerCommand::SelectTab(idx % tabs));
        }
        samples.push(start.elapsed());
    }
    report_batch_bench("app.multi_tab_20_switch", warmup, batch, samples, alloc);
}

#[test]
#[ignore]
fn bench_multi_tab_20_spread_toggle() {
    let tabs = 20;
    let (mut svc, _io) = setup_multi_tab(tabs, 500);
    svc.execute(ViewerCommand::OpenItem(0));

    let warmup = 5;
    let iters = 60;
    for i in 0..warmup {
        let mode = if i % 2 == 0 {
            DisplayMode::ToLeft
        } else {
            DisplayMode::Single
        };
        svc.execute(ViewerCommand::SetDisplayMode(mode));
    }
    let (_, alloc) = measure_alloc(|| {
        svc.execute(ViewerCommand::SetDisplayMode(DisplayMode::ToLeft));
    });
    let mut samples = Vec::with_capacity(iters);
    for i in 0..iters {
        let mode = if i % 2 == 0 {
            DisplayMode::Single
        } else {
            DisplayMode::ToLeft
        };
        let start = Instant::now();
        svc.execute(ViewerCommand::SetDisplayMode(mode));
        samples.push(start.elapsed());
    }
    report_bench("app.multi_tab_20_spread_toggle", warmup, samples, alloc);
}

#[test]
#[ignore]
fn bench_multi_tab_20_close_restore() {
    let tabs = 20;
    let (mut svc, _io) = setup_multi_tab(tabs, 500);
    let warmup = 5;
    let iters = 40;
    for _ in 0..warmup {
        svc.execute(ViewerCommand::CloseTab(tabs - 1));
        svc.execute(ViewerCommand::RestoreTab);
    }
    let (_, alloc) = measure_alloc(|| {
        svc.execute(ViewerCommand::CloseTab(tabs - 1));
        svc.execute(ViewerCommand::RestoreTab);
    });
    let mut samples = Vec::with_capacity(iters);
    for _ in 0..iters {
        let start = Instant::now();
        svc.execute(ViewerCommand::CloseTab(tabs - 1));
        svc.execute(ViewerCommand::RestoreTab);
        samples.push(start.elapsed());
    }
    report_bench("app.multi_tab_20_close_restore", warmup, samples, alloc);
}
