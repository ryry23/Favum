use favum_application::viewing::{ViewerCommand, ViewerService};
use std::path::{Path, PathBuf};

pub(super) const NAV_ACTION_BAR: f32 = 28.;
pub(super) const NAV_RAIL_WIDTH: f32 = 38.;
pub(super) const NAV_ROW: f32 = 28.;
pub(super) const NAV_STICKY_MAX: usize = 5;
pub(super) const NAV_STICKY_ELLIPSIS: f32 = 20.;
const NAV_ROW_INDENT_STEP: f32 = 14.;
const NAV_ROW_CHROME_WIDTH: f32 = 72.;
const NAV_CHAR_WIDTH_ASCII: f32 = 7.5;
const NAV_CHAR_WIDTH_WIDE: f32 = 13.5;

/// Estimates the rendered pixel width of a sidebar row without synchronous text shaping.
pub(super) fn estimate_nav_row_width(depth: usize, label: &str) -> f32 {
    let text_width: f32 = label
        .chars()
        .map(|ch| {
            if ch.is_ascii() {
                NAV_CHAR_WIDTH_ASCII
            } else {
                NAV_CHAR_WIDTH_WIDE
            }
        })
        .sum();
    depth as f32 * NAV_ROW_INDENT_STEP + NAV_ROW_CHROME_WIDTH + text_width
}

fn sticky_nav_height(rows: &[NavRow], heights: &[f32], offset: f32, max_rows: usize) -> f32 {
    sticky_nav_items(rows, heights, offset, max_rows)
        .iter()
        .map(|item| match item {
            StickyNavItem::Row(idx) => heights.get(*idx).copied().unwrap_or(0.),
            StickyNavItem::Ellipsis => NAV_STICKY_ELLIPSIS,
        })
        .sum()
}

pub(super) fn reveal_nav_offset(
    rows: &[NavRow],
    heights: &[f32],
    y: f32,
    max_sticky_rows: usize,
) -> f32 {
    if y <= 0. {
        return 0.;
    }
    let ideal_sticky = sticky_nav_height(rows, heights, y, max_sticky_rows);
    let mut offset = (y - ideal_sticky).max(0.);
    for _ in 0..max_sticky_rows.saturating_add(2) {
        if offset <= 0. {
            return 0.;
        }
        let actual_sticky = sticky_nav_height(rows, heights, offset, max_sticky_rows);
        if y - offset >= actual_sticky {
            break;
        }
        offset = (y - actual_sticky).max(0.);
    }
    offset
}

pub(super) fn tree_name_command(path: PathBuf) -> ViewerCommand {
    ViewerCommand::OpenFolder(path)
}
pub(super) fn tree_toggle_command(path: PathBuf) -> ViewerCommand {
    ViewerCommand::ToggleBranch(path)
}
pub(crate) fn should_toggle_on_tree_click(
    selected: bool,
    expanded: bool,
    tree_known: bool,
    known_empty: bool,
) -> bool {
    if tree_known && known_empty {
        return false;
    }
    selected || !expanded
}

#[derive(Clone)]
pub(super) enum NavRow {
    Root {
        index: usize,
        path: PathBuf,
    },
    Folder {
        origin: PathBuf,
        path: PathBuf,
        depth: usize,
    },
}
impl NavRow {
    pub(super) fn height(&self) -> f32 {
        match self {
            Self::Root { .. } | Self::Folder { .. } => NAV_ROW,
        }
    }
    pub(super) fn sticky_level(&self) -> Option<usize> {
        match self {
            Self::Root { .. } => Some(0),
            Self::Folder { depth, .. } => Some(*depth),
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum StickyNavItem {
    Row(usize),
    Ellipsis,
}

pub(super) fn sticky_nav_items(
    rows: &[NavRow],
    heights: &[f32],
    offset: f32,
    max_rows: usize,
) -> Vec<StickyNavItem> {
    if offset <= 0. || max_rows == 0 || rows.is_empty() {
        return Vec::new();
    }
    let mut y = 0.;
    let mut ancestors: Vec<(usize, usize)> = Vec::new();
    let mut found = false;
    for (i, (row, height)) in rows.iter().zip(heights.iter()).enumerate() {
        if y + height > offset {
            let Some(level) = row.sticky_level() else {
                return Vec::new();
            };
            while ancestors.last().is_some_and(|(l, _)| *l >= level) {
                ancestors.pop();
            }
            found = true;
            break;
        }
        match row.sticky_level() {
            Some(level) => {
                while ancestors.last().is_some_and(|(l, _)| *l >= level) {
                    ancestors.pop();
                }
                ancestors.push((level, i));
            }
            None => {
                ancestors.clear();
            }
        }
        y += height;
    }
    if !found {
        return Vec::new();
    }
    if ancestors.len() <= max_rows {
        return ancestors
            .into_iter()
            .map(|(_, idx)| StickyNavItem::Row(idx))
            .collect();
    }
    if max_rows <= 3 {
        let start = ancestors.len().saturating_sub(max_rows);
        return ancestors[start..]
            .iter()
            .map(|(_, idx)| StickyNavItem::Row(*idx))
            .collect();
    }
    let tail_len = max_rows - 3;
    let tail_start = ancestors.len() - tail_len;
    let mut items = Vec::with_capacity(max_rows);
    items.push(StickyNavItem::Row(ancestors[0].1));
    items.push(StickyNavItem::Row(ancestors[1].1));
    items.push(StickyNavItem::Ellipsis);
    items.extend(
        ancestors[tail_start..]
            .iter()
            .map(|(_, idx)| StickyNavItem::Row(*idx)),
    );
    items
}

pub(super) fn find_active_nav_index(
    rows: &[NavRow],
    active_origin: &Path,
    active_folder: &Path,
) -> Option<usize> {
    rows.iter().position(|row| match row {
        NavRow::Root { path, .. } => path == active_origin && path == active_folder,
        NavRow::Folder { origin, path, .. } => origin == active_origin && path == active_folder,
    })
}

pub(super) fn visible_uniform_nav(
    count: usize,
    row_height: f32,
    view: f32,
    offset: &mut f32,
) -> std::ops::Range<usize> {
    if count == 0 || row_height <= 0. {
        *offset = 0.;
        return 0..0;
    }
    let total = count as f32 * row_height;
    *offset = offset.clamp(0., (total - view).max(0.));
    let start = ((*offset / row_height).floor() as usize).min(count);
    let end = (((*offset + view) / row_height).ceil() as usize).min(count);
    start..end
}

#[cfg(test)]
pub(super) fn visible_nav(heights: &[f32], view: f32, offset: &mut f32) -> std::ops::Range<usize> {
    let total: f32 = heights.iter().sum();
    *offset = offset.clamp(0., (total - view).max(0.));
    let mut y = 0.;
    let mut start = heights.len();
    let mut end = heights.len();
    for (i, height) in heights.iter().enumerate() {
        if y + height > *offset && start == heights.len() {
            start = i;
        }
        y += height;
        if y >= *offset + view {
            end = i + 1;
            break;
        }
    }
    start.min(heights.len())..end.min(heights.len())
}

fn collect_tree(
    service: &mut ViewerService,
    origin: &PathBuf,
    path: PathBuf,
    depth: usize,
    rows: &mut Vec<NavRow>,
) {
    if depth > 64 {
        return;
    }
    rows.push(NavRow::Folder {
        origin: origin.clone(),
        path: path.clone(),
        depth,
    });
    if service.view_model().is_expanded(origin, &path) {
        service.ensure_tree(path.clone());
        let children = service.view_model().tree_folders(&path).to_vec();
        for child in children {
            collect_tree(service, origin, child, depth + 1, rows);
        }
    }
}

pub(super) fn nav_rows(service: &mut ViewerService) -> Vec<NavRow> {
    let mut rows = Vec::new();
    let roots: Vec<_> = service.view_model().roots().cloned().collect();
    if roots.is_empty() {
        return rows;
    }
    for (index, path) in roots.iter().enumerate() {
        rows.push(NavRow::Root {
            index,
            path: path.clone(),
        });
        if service.view_model().is_expanded(path, path) {
            service.ensure_tree(path.clone());
            let children = service.view_model().tree_folders(path).to_vec();
            for child in children {
                collect_tree(service, path, child, 1, &mut rows);
            }
        }
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::{
        NavRow, find_active_nav_index, tree_name_command, tree_toggle_command, visible_nav,
    };
    use favum_application::viewing::ViewerCommand;
    use std::path::PathBuf;
    #[test]
    fn visible_nav_keeps_partial_rows_and_clamps_offset() {
        let heights = [28., 28., 28., 28., 9.];
        let mut y = 40.;
        assert_eq!(visible_nav(&heights, 56., &mut y), 1..4);
        y = 999.;
        assert_eq!(visible_nav(&heights, 56., &mut y), 2..5);
        assert_eq!(y, 65.);
    }
    #[test]
    fn tree_name_click_selects_without_toggling() {
        let path = PathBuf::from("root/a");
        assert_eq!(
            tree_name_command(path.clone()),
            ViewerCommand::OpenFolder(path.clone())
        );
        assert_eq!(
            tree_toggle_command(path.clone()),
            ViewerCommand::ToggleBranch(path)
        );
    }
    #[test]
    fn should_toggle_on_tree_click_expands_unselected_and_toggles_selected() {
        // Known empty never toggles.
        assert!(!super::should_toggle_on_tree_click(
            false, false, true, true
        ));
        assert!(!super::should_toggle_on_tree_click(true, false, true, true));
        assert!(!super::should_toggle_on_tree_click(true, true, true, true));
        // Unselected: expand when closed, keep open when expanded.
        assert!(super::should_toggle_on_tree_click(
            false, false, false, false
        ));
        assert!(super::should_toggle_on_tree_click(
            false, false, true, false
        ));
        assert!(!super::should_toggle_on_tree_click(
            false, true, false, false
        ));
        assert!(!super::should_toggle_on_tree_click(
            false, true, true, false
        ));
        // Selected: always toggle when not known empty.
        assert!(super::should_toggle_on_tree_click(
            true, false, false, false
        ));
        assert!(super::should_toggle_on_tree_click(true, true, false, false));
        assert!(super::should_toggle_on_tree_click(true, true, true, false));
    }
    #[test]
    fn reveal_nav_offset_pins_active_below_sticky_header() {
        let root = PathBuf::from("root");
        let mut rows = vec![
            NavRow::Root {
                index: 0,
                path: root.clone(),
            }, // 0: y=0..28
            NavRow::Folder {
                origin: root.clone(),
                path: root.join("d1"),
                depth: 1,
            }, // 1: y=28..56
        ];
        for i in 0..10 {
            rows.push(NavRow::Folder {
                origin: root.clone(),
                path: root.join(format!("d1/sib{i}")),
                depth: 2,
            });
        }
        let active_idx = rows.len();
        rows.push(NavRow::Folder {
            origin: root.clone(),
            path: root.join("d1/target"),
            depth: 2,
        });
        let heights: Vec<_> = rows.iter().map(NavRow::height).collect();
        let y: f32 = heights.iter().take(active_idx).sum();
        let offset = super::reveal_nav_offset(&rows, &heights, y, 5);
        assert_eq!(offset, y - 56.);
        let sticky_h = super::sticky_nav_height(&rows, &heights, offset, 5);
        assert_eq!(sticky_h, 56.);
        assert_eq!(y - offset, sticky_h);
        assert_eq!(super::reveal_nav_offset(&rows, &heights, 28., 5), 0.);
    }
    #[test]
    fn sticky_nav_pins_ancestors_without_repeating_rows() {
        let root = PathBuf::from("root");
        let mut rows = vec![
            NavRow::Root {
                index: 0,
                path: root.clone(),
            },
            NavRow::Folder {
                origin: root.clone(),
                path: root.join("d1"),
                depth: 1,
            },
        ];
        for i in 0..10 {
            rows.push(NavRow::Folder {
                origin: root.clone(),
                path: root.join(format!("d1/sib{i}")),
                depth: 2,
            });
        }
        let heights: Vec<_> = rows.iter().map(NavRow::height).collect();
        assert!(super::sticky_nav_items(&rows, &heights, 0., 5).is_empty());
        assert_eq!(
            super::sticky_nav_items(&rows, &heights, 60., 5),
            vec![super::StickyNavItem::Row(0), super::StickyNavItem::Row(1)]
        );
        assert_eq!(
            super::sticky_nav_items(&rows, &heights, 90., 5),
            vec![super::StickyNavItem::Row(0), super::StickyNavItem::Row(1)]
        );
    }
    #[test]
    fn find_active_nav_index_returns_matching_row() {
        let root = PathBuf::from("root");
        let child = PathBuf::from("root/a");
        let rows = vec![
            NavRow::Root {
                index: 0,
                path: root.clone(),
            },
            NavRow::Folder {
                origin: root.clone(),
                path: child.clone(),
                depth: 1,
            },
        ];
        assert_eq!(find_active_nav_index(&rows, &root, &root), Some(0));
        assert_eq!(find_active_nav_index(&rows, &root, &child), Some(1));
    }
    #[test]
    fn estimate_nav_row_width_accounts_for_depth_and_wide_chars() {
        let base = super::estimate_nav_row_width(0, "abc");
        let deeper = super::estimate_nav_row_width(2, "abc");
        let wide = super::estimate_nav_row_width(0, "あいう");
        assert!(deeper > base);
        assert!(wide > base);
    }

    #[test]
    #[ignore]
    fn bench_nav_tree_sticky_5000() {
        use std::time::{Duration, Instant};

        let root = PathBuf::from("C:/library");
        let mut rows = Vec::with_capacity(5000);
        rows.push(NavRow::Root {
            index: 0,
            path: root.clone(),
        });
        for i in 1..5000usize {
            let depth = 1 + (i % 6);
            rows.push(NavRow::Folder {
                origin: root.clone(),
                path: root.join(format!("dir_{:04}", i)),
                depth,
            });
        }
        let heights: Vec<f32> = rows.iter().map(NavRow::height).collect();
        let max_offset = (rows.len() as f32) * super::NAV_ROW;

        let warmup = 20usize;
        let iters = 200usize;
        let mut samples = Vec::with_capacity(iters);
        let mut alloc = crate::alloc_counter::AllocStats::default();
        for step in 0..(warmup + iters) {
            let offset = ((step * 173) as f32 * super::NAV_ROW) % max_offset;
            if step == warmup {
                let (_, stats) = crate::alloc_counter::measure_alloc(|| {
                    let sticky =
                        super::sticky_nav_items(&rows, &heights, offset, super::NAV_STICKY_MAX);
                    let reveal =
                        super::reveal_nav_offset(&rows, &heights, offset, super::NAV_STICKY_MAX);
                    std::hint::black_box((sticky, reveal));
                });
                alloc = stats;
            } else {
                let t0 = Instant::now();
                let sticky =
                    super::sticky_nav_items(&rows, &heights, offset, super::NAV_STICKY_MAX);
                let reveal =
                    super::reveal_nav_offset(&rows, &heights, offset, super::NAV_STICKY_MAX);
                std::hint::black_box((sticky, reveal));
                let elapsed = t0.elapsed();
                if step > warmup {
                    samples.push(elapsed);
                }
            }
        }
        samples.sort();
        let count = samples.len();
        let total: Duration = samples.iter().copied().sum();
        let avg_ms = total.as_secs_f64() * 1000.0 / count as f64;
        let p25_idx = ((count as f64) * 0.25).ceil() as usize;
        let p75_idx = ((count as f64) * 0.75).ceil() as usize;
        let p95_idx = ((count as f64) * 0.95).ceil() as usize;
        let p25_ms = samples[p25_idx.saturating_sub(1).min(count - 1)].as_secs_f64() * 1000.0;
        let p50_ms = samples[count / 2].as_secs_f64() * 1000.0;
        let p75_ms = samples[p75_idx.saturating_sub(1).min(count - 1)].as_secs_f64() * 1000.0;
        let p95_ms = samples[p95_idx.saturating_sub(1).min(count - 1)].as_secs_f64() * 1000.0;
        let max_ms = samples[count - 1].as_secs_f64() * 1000.0;
        let iqr_ms = (p75_ms - p25_ms).max(0.0);
        println!(
            "BENCH pres.nav_tree_sticky_5000: n={count} warmup={warmup} avg={avg_ms:.4}ms p50={p50_ms:.4}ms p95={p95_ms:.4}ms max={max_ms:.4}ms iqr={iqr_ms:.4}ms allocs={} alloc_kb={:.1}KB peak_kb={:.1}KB",
            alloc.allocs,
            alloc.alloc_kb(),
            alloc.peak_kb()
        );
    }
}
