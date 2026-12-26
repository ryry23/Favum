use super::*;
#[test]
fn spread_is_centered_adjacent_and_right_to_left() {
    for (w, h) in [(1100., 720.), (3840., 2160.)] {
        let r = rects(w, h, &[4135. / 5845., 0.5]);
        assert!((r[0][0] - (r[1][0] + r[1][2])).abs() < 0.001);
        assert_eq!(r[0][3], r[1][3]);
        assert!((r[1][0] - (w - r[0][0] - r[0][2])).abs() < 0.001);
        assert!(r[0][3] <= h);
    }
}
#[test]
fn left_to_right_puts_the_first_ratio_on_the_left() {
    let ratios = [4135. / 5845., 0.5];
    let rtl = placed(1100., 720., &ratios, false);
    let ltr = placed(1100., 720., &ratios, true);
    assert!(rtl[0][0] > rtl[1][0]);
    assert!(ltr[0][0] < ltr[1][0]);
    assert!((ltr[0][0] + ltr[0][2] - ltr[1][0]).abs() < 0.001);
    assert!((ltr[0][2] - rtl[0][2]).abs() < 0.001);
    assert!((ltr[1][2] - rtl[1][2]).abs() < 0.001);
    assert!((ltr[0][0] - (1100. - (ltr[1][0] + ltr[1][2]))).abs() < 0.001);
}
#[test]
fn thumbnail_request_uses_256_up_to_320_and_512_above() {
    assert_eq!(thumbnail_request(160., 1.), 256);
    assert_eq!(thumbnail_request(160., 2.), 256);
    assert_eq!(thumbnail_request(224., 2.), 256);
    assert_eq!(thumbnail_request(320., 2.), 256);
    assert_eq!(thumbnail_request(320., 4.), 256);
    assert_eq!(thumbnail_request(448., 1.), 512);
    assert_eq!(thumbnail_request(560., 2.), 512);
}
#[test]
fn anchored_offset_keeps_the_first_visible_item_near_the_top() {
    assert_eq!(anchored_offset(0., 4, 172., 332., 800.), 0.);
    assert_eq!(anchored_offset(172., 4, 172., 332., 688.), 664.);
    assert_eq!(anchored_offset(344., 4, 172., 172., 800.), 344.);
}
#[test]
fn thumbnail_scroll_steps_once_per_notch_and_after_forty_points() {
    let mut sum = 0.;
    assert_eq!(thumbnail_scroll_steps(&mut sum, 30., true), 0);
    assert_eq!(sum, 30.);
    assert_eq!(thumbnail_scroll_steps(&mut sum, 20., true), 1);
    assert_eq!(sum, 10.);
    assert_eq!(thumbnail_scroll_steps(&mut sum, -5., true), 0);
    assert_eq!(sum, -5.);
    assert_eq!(thumbnail_scroll_steps(&mut sum, 1., false), 1);
    assert_eq!(sum, 0.);
    assert_eq!(thumbnail_scroll_steps(&mut sum, -2., false), -1);
}
#[test]
fn seek_maps_edges_and_reverses_for_right_to_left() {
    assert_eq!(
        seek_index(seek_ratio(seek_t(0., 0., 100.), false), 70),
        Some(0)
    );
    assert_eq!(
        seek_index(seek_ratio(seek_t(100., 0., 100.), false), 70),
        Some(69)
    );
    assert_eq!(
        seek_index(seek_ratio(seek_t(100., 0., 100.), true), 70),
        Some(0)
    );
    assert_eq!(
        seek_index(seek_ratio(seek_t(0., 0., 100.), true), 70),
        Some(69)
    );
    assert_eq!(seek_index(0.4, 0), None);
    assert_eq!(seek_index(0.4, 1), Some(0));
    assert_eq!(seek_t(-10., 0., 100.), 0.);
    assert_eq!(seek_t(10., 0., 0.), 0.);
}
#[test]
fn last_unit_snaps_progress_to_the_end() {
    assert_eq!(seek_progress(0, 70, false), 0.);
    assert!((seek_progress(22, 70, false) - 22. / 69.).abs() < 0.0001);
    assert_eq!(seek_progress(68, 70, true), 1.);
    assert_eq!(seek_progress(0, 1, true), 0.5);
    assert_eq!(seek_ratio(seek_progress(68, 70, true), true), 0.);
}
#[test]
fn preview_stays_inside_the_image_pane() {
    assert_eq!(preview_left(10., 80., 200., 400.), 200.);
    assert_eq!(preview_left(590., 80., 200., 400.), 520.);
    assert_eq!(preview_left(400., 80., 200., 400.), 360.);
    assert!(in_seek_band(700., 720., SEEK_HIT));
    assert!(!in_seek_band(690., 720., SEEK_HIT));
}
#[test]
fn footer_hit_excludes_edges_and_reserves_content() {
    for (w, h) in [(800., 720.), (1920., 1080.)] {
        let f = footer_rect(200., w, h, false);
        let t = track_rect(f, 0., 0.);
        assert_eq!(
            (f.top, t.left, t.left + t.width, t.center),
            (h - 38., 218., w - 18., h - 22.)
        );
        assert_eq!(content_bottom(h, false, true), f.top);
        assert_eq!(content_bottom(h, false, false), h);
        assert!(in_seek_hit(218., h - 34., f, t));
        assert!(in_seek_hit(w - 18., h - 10.1, f, t));
        assert!(!in_seek_hit(217., t.center, f, t));
        for offset in 0..=10 {
            assert!(!in_seek_hit(300., h - offset as f32, f, t));
        }
    }
}
#[test]
fn floating_footer_stays_visible_over_track_without_resizing() {
    let f = footer_rect(0., 800., 720., true);
    let t = track_rect(f, 0., 0.);
    assert_eq!((f.left, f.top, f.width, t.center), (20., 664., 760., 683.));
    assert_eq!(content_bottom(720., true, true), 720.);
    assert!(f.revealed(100., 700., 720., false));
    assert!(f.revealed(100., 670., 720., true));
    assert!(!f.revealed(100., 660., 720., true));
    assert!(in_seek_hit(100., 683., f, t));
    assert!(!in_seek_hit(100., 711., f, t));
}
#[test]
fn slots_and_narrow_track_clamp() {
    let f = footer_rect(200., 800., 720., false);
    let t = track_rect(f, 80., 120.);
    assert_eq!((t.left, t.width), (298., 364.));
    assert_eq!(t.ratio(480.), 0.5);
    assert_eq!(t.ratio(0.), 0.);
    assert_eq!(t.ratio(800.), 1.);
    let f = footer_rect(200., 230., 720., false);
    let t = track_rect(f, 80., 120.);
    assert_eq!(t.width, 0.);
    assert!(!in_seek_hit(t.left, t.center, f, t));
}
#[test]
fn media_clock_floors_and_sanitizes() {
    for (secs, expected) in [
        (0., "0:00"),
        (-2., "0:00"),
        (f64::NAN, "0:00"),
        (59.9, "0:59"),
        (90., "1:30"),
        (3599.99, "59:59"),
        (3661., "1:01:01"),
    ] {
        assert_eq!(format_duration(secs), expected);
    }
}
#[test]
fn media_controls_reserve_space_without_hitting_seek() {
    for floating in [false, true] {
        let f = footer_rect(0., 800., 720., floating);
        let m = media_layout(f, 3661.);
        assert!(m.time_width > 0.);
        assert!(
            (m.time_left() - (m.track.left + m.track.width) - MEDIA_SEEK_TIME_GAP).abs() < 0.01
        );
        for duration in [305., 754., 3661.] {
            let text_len = format_duration(duration).len() * 2 + 3;
            assert!(media_time_width(duration) >= text_len as f32 * 7.);
        }
        for c in [
            Control::Previous,
            Control::Play,
            Control::Next,
            Control::Speaker,
        ] {
            let x = m.center(c);
            assert!(m.hit(x, m.track.center) == Some(c));
            assert!(!in_seek_hit(x, m.track.center, f, m.track));
        }
        assert!(m.in_popup(m.speaker, f.top - 1.));
        assert!(!m.in_popup(m.speaker - 16., f.top - 1.));
        assert_eq!(m.volume_at(f.top), 0.);
        assert_eq!(m.volume_at(f.top - 48.), 0.5);
        assert_eq!(m.volume_at(0.), 1.);
    }
    let m = media_layout(footer_rect(100., 390., 720., false), 90.);
    assert_eq!(m.time_width, 0.);
    assert!(m.track.width > 0.);
    assert!(
        ((m.speaker - m.button * 0.5) - (m.track.left + m.track.width) - MEDIA_SEEK_TIME_GAP).abs()
            < 0.01
    );
    assert_eq!(
        media_layout(footer_rect(0., 800., 720., false), 0.).time_width,
        0.
    );
}
#[test]
fn view_bound_rounds_each_side_up_to_256() {
    assert_eq!(view_bound(100.0, 1.0), 256);
    assert_eq!(view_bound(1080.0, 1.0), 1280);
    assert_eq!(view_bound(1920.0, 1.0), 2048);
    assert_eq!(view_bound(3840.0, 1.0), 3840);
    assert_eq!(view_bound(4000.0, 1.0), 4096);
    assert_eq!(view_bound(100.0, 2.0), 256);
}
#[test]
fn compute_frame_handles_normal_and_fullscreen() {
    let normal = compute_frame(1200., 800., 36., 220., false, true);
    assert_eq!(normal.top, 36.);
    assert_eq!(normal.left, 225.);
    assert_eq!(normal.bottom, 762.);
    assert!(normal.shown);
    assert!(!normal.contains_content(224., 50.));
    assert!(!normal.contains_content(300., 35.));
    assert!(normal.contains_content(225., 36.));
    assert!(!normal.contains_content(300., normal.bottom));
    assert!(!normal.contains_content(300., normal.bottom + 18.));

    let hidden_footer = compute_frame(1200., 800., 36., 220., false, false);
    assert_eq!(hidden_footer.bottom, 800.);
    assert!(!hidden_footer.shown);

    let full = compute_frame(1200., 800., 36., 220., true, true);
    assert_eq!(full.top, 0.);
    assert_eq!(full.left, 0.);
    assert_eq!(full.bottom, 800.);
    assert!(full.contains_content(0., 0.));
}

#[test]
fn rects_returns_empty_for_non_positive_viewport() {
    assert!(rects(-10., 100., &[1.0]).is_empty());
    assert!(rects(100., -10., &[1.0]).is_empty());
    assert!(rects(0., 100., &[1.0]).is_empty());
    assert!(rects(100., 0., &[1.0]).is_empty());
    assert!(rects(100., 100., &[0.0]).is_empty());
}

#[test]
#[ignore]
fn bench_layout_spread_and_frame() {
    use std::time::{Duration, Instant};

    let ratios = [0.707_f32, 0.707_f32];
    let warmup = 10usize;
    let batches = 50usize;
    let batch = 2000usize;

    let run_batch = || {
        for i in 0..batch {
            let w = 1280.0 + (i % 64) as f32;
            let h = 720.0 + (i % 32) as f32;
            let frame = compute_frame(w, h, 36., 220., false, true);
            let cw = w - frame.left;
            let ch = frame.bottom - frame.top;
            let p = placed(cw, ch, &ratios, i % 2 == 0);
            let single = fit_rect(cw, ch, 1.5);
            std::hint::black_box((frame, p, single));
        }
    };

    for _ in 0..warmup {
        run_batch();
    }
    let (_, alloc) = crate::alloc_counter::measure_alloc(run_batch);
    let mut samples = Vec::with_capacity(batches);
    for _ in 0..batches {
        let t0 = Instant::now();
        run_batch();
        samples.push(t0.elapsed());
    }
    samples.sort();
    let count = samples.len();
    let total: Duration = samples.iter().copied().sum();
    let avg_ms = total.as_secs_f64() * 1000.0 / (count * batch) as f64;
    let p25_idx = ((count as f64) * 0.25).ceil() as usize;
    let p75_idx = ((count as f64) * 0.75).ceil() as usize;
    let p95_idx = ((count as f64) * 0.95).ceil() as usize;
    let p25_ms =
        samples[p25_idx.saturating_sub(1).min(count - 1)].as_secs_f64() * 1000.0 / batch as f64;
    let p50_ms = samples[count / 2].as_secs_f64() * 1000.0 / batch as f64;
    let p75_ms =
        samples[p75_idx.saturating_sub(1).min(count - 1)].as_secs_f64() * 1000.0 / batch as f64;
    let p95_ms =
        samples[p95_idx.saturating_sub(1).min(count - 1)].as_secs_f64() * 1000.0 / batch as f64;
    let max_ms = samples[count - 1].as_secs_f64() * 1000.0 / batch as f64;
    let iqr_ms = (p75_ms - p25_ms).max(0.0);
    let ns_op = p50_ms * 1_000_000.0;
    let allocs_per_op = alloc.allocs / batch;
    println!(
        "BENCH pres.layout_spread_and_frame: n={count} batch={batch} warmup={warmup} avg={avg_ms:.5}ms p50={p50_ms:.5}ms p95={p95_ms:.5}ms max={max_ms:.5}ms iqr={iqr_ms:.5}ms ns_op={ns_op:.1}ns allocs={allocs_per_op} alloc_kb={:.2}KB",
        alloc.alloc_kb() / batch as f64
    );
}
