use pixhive_application::viewing::{NavGroup, ViewerCommand, ViewerService};
use std::path::{Path, PathBuf};

pub(super) const NAV_ACTION_BAR: f32 = 28.;
pub(super) const NAV_HEADING: f32 = 36.;
pub(super) const NAV_ROW: f32 = 28.;
pub(super) const NAV_BREAK: f32 = 18.;
pub(super) const NAV_RULE: f32 = 9.;
pub(super) const NAV_STICKY_MAX: usize = 7;
pub(super) const NAV_STICKY_ELLIPSIS: f32 = 20.;

fn sticky_nav_height(
    rows: &[NavRow],
    heights: &[f32],
    offset: f32,
    max_rows: usize,
    active_idx: Option<usize>,
) -> f32 {
    sticky_nav_items(rows, heights, offset, max_rows, active_idx)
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
    active_idx: usize,
    y: f32,
    max_sticky_rows: usize,
) -> f32 {
    if y <= 0. {
        return 0.;
    }
    let ideal_sticky = sticky_nav_height(rows, heights, y, max_sticky_rows, Some(active_idx));
    let mut offset = (y - ideal_sticky).max(0.);
    // Guard against a deeply nested sibling above the active row creating a taller
    // sticky stack that would cover the active row.
    for _ in 0..max_sticky_rows.saturating_add(2) {
        if offset <= 0. {
            return 0.;
        }
        let actual_sticky =
            sticky_nav_height(rows, heights, offset, max_sticky_rows, Some(active_idx));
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
pub(super) fn tree_toggle_command(group: NavGroup, path: PathBuf) -> ViewerCommand {
    ViewerCommand::ToggleBranch { group, path }
}
pub(crate) fn should_expand_on_tree_click(
    expanded: bool,
    tree_known: bool,
    known_empty: bool,
) -> bool {
    !expanded && !(tree_known && known_empty)
}

#[derive(Clone)]
pub(super) enum NavRow {
    Heading(NavGroup),
    Root {
        group: NavGroup,
        index: usize,
        path: PathBuf,
    },
    Folder {
        group: NavGroup,
        origin: PathBuf,
        path: PathBuf,
        depth: usize,
    },
    Break,
    Rule,
}
impl NavRow {
    pub(super) fn height(&self) -> f32 {
        match self {
            Self::Heading(_) => NAV_HEADING,
            Self::Break => NAV_BREAK,
            Self::Rule => NAV_RULE,
            Self::Root { .. } | Self::Folder { .. } => NAV_ROW,
        }
    }
    pub(super) fn sticky_level(&self) -> Option<usize> {
        match self {
            Self::Heading(_) => Some(0),
            Self::Root { .. } => Some(1),
            Self::Folder { depth, .. } => Some(1 + depth),
            Self::Break | Self::Rule => None,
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
    active_idx: Option<usize>,
) -> Vec<StickyNavItem> {
    if offset <= 0. || max_rows == 0 || rows.is_empty() {
        return Vec::new();
    }
    let mut y = 0.;
    let mut ancestors: Vec<(usize, usize)> = Vec::new();
    let mut result: Option<Vec<usize>> = None;
    let mut active_passed = false;
    for (i, (row, height)) in rows.iter().zip(heights.iter()).enumerate() {
        if y + height > offset {
            let Some(level) = row.sticky_level() else {
                return Vec::new();
            };
            while ancestors.last().is_some_and(|(l, _)| *l >= level) {
                ancestors.pop();
            }
            let mut pinned: Vec<usize> = ancestors.iter().map(|(_, idx)| *idx).collect();
            if active_passed
                && let Some(act) = active_idx
                && pinned.last() != Some(&act)
                && !pinned.is_empty()
            {
                pinned.push(act);
            }
            result = Some(pinned);
            break;
        }
        if active_idx == Some(i) {
            active_passed = true;
        }
        match row.sticky_level() {
            Some(level) => {
                while ancestors.last().is_some_and(|(l, _)| *l >= level) {
                    ancestors.pop();
                }
                ancestors.push((level, i));
            }
            None => {
                if matches!(row, NavRow::Break) {
                    ancestors.clear();
                    active_passed = false;
                } else {
                    while ancestors.last().is_some_and(|(l, _)| *l >= 1) {
                        ancestors.pop();
                    }
                    active_passed = false;
                }
            }
        }
        y += height;
    }
    let Some(pinned) = result else {
        return Vec::new();
    };
    if pinned.len() <= max_rows {
        return pinned.into_iter().map(StickyNavItem::Row).collect();
    }
    if max_rows <= 3 {
        let start = pinned.len().saturating_sub(max_rows);
        return pinned[start..]
            .iter()
            .copied()
            .map(StickyNavItem::Row)
            .collect();
    }
    let tail_len = max_rows - 3;
    let tail_start = pinned.len() - tail_len;
    let mut items = Vec::with_capacity(max_rows);
    items.push(StickyNavItem::Row(pinned[0]));
    items.push(StickyNavItem::Row(pinned[1]));
    items.push(StickyNavItem::Ellipsis);
    items.extend(pinned[tail_start..].iter().copied().map(StickyNavItem::Row));
    items
}

pub(super) fn find_active_nav_index(
    rows: &[NavRow],
    active_group: NavGroup,
    active_origin: &Path,
    active_folder: &Path,
) -> Option<usize> {
    rows.iter().position(|row| match row {
        NavRow::Root { group, path, .. } => {
            *group == active_group && path == active_origin && path == active_folder
        }
        NavRow::Folder {
            group,
            origin,
            path,
            ..
        } => *group == active_group && origin == active_origin && path == active_folder,
        _ => false,
    })
}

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
    group: NavGroup,
    origin: &PathBuf,
    path: PathBuf,
    depth: usize,
    rows: &mut Vec<NavRow>,
) {
    if depth > 64 {
        return;
    }
    rows.push(NavRow::Folder {
        group,
        origin: origin.clone(),
        path: path.clone(),
        depth,
    });
    if service.view_model().is_expanded(group, origin, &path) {
        service.ensure_tree(path.clone());
        for child in service.view_model().tree_folders(&path) {
            collect_tree(service, group, origin, child, depth + 1, rows);
        }
    }
}

pub(super) fn nav_rows(service: &mut ViewerService) -> Vec<NavRow> {
    let mut rows = Vec::new();
    let opened: Vec<_> = service.view_model().opened().cloned().collect();
    let favorites: Vec<_> = service.view_model().favorites().cloned().collect();
    if opened.is_empty() && favorites.is_empty() {
        return rows;
    }
    rows.push(NavRow::Heading(NavGroup::Favorites));
    if service.view_model().group_open(NavGroup::Favorites) {
        for (index, path) in favorites.iter().enumerate() {
            rows.push(NavRow::Root {
                group: NavGroup::Favorites,
                index,
                path: path.clone(),
            });
            if service
                .view_model()
                .is_expanded(NavGroup::Favorites, path, path)
            {
                service.ensure_tree(path.clone());
                for child in service.view_model().tree_folders(path) {
                    collect_tree(service, NavGroup::Favorites, path, child, 1, &mut rows);
                }
            }
        }
    }
    if !favorites.is_empty() && !opened.is_empty() {
        rows.push(NavRow::Break);
    }
    if !opened.is_empty() {
        rows.push(NavRow::Heading(NavGroup::Opened));
        if service.view_model().group_open(NavGroup::Opened) {
            let several = opened.len() > 1;
            for (index, path) in opened.iter().enumerate() {
                rows.push(NavRow::Root {
                    group: NavGroup::Opened,
                    index,
                    path: path.clone(),
                });
                if service
                    .view_model()
                    .is_expanded(NavGroup::Opened, path, path)
                {
                    service.ensure_tree(path.clone());
                    for child in service.view_model().tree_folders(path) {
                        collect_tree(service, NavGroup::Opened, path, child, 1, &mut rows);
                    }
                }
                if several && index + 1 < opened.len() {
                    rows.push(NavRow::Rule);
                }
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
    use pixhive_application::viewing::{NavGroup, ViewerCommand};
    use std::path::PathBuf;
    #[test]
    fn visible_nav_keeps_partial_rows_and_clamps_offset() {
        let heights = [36., 28., 28., 28., 18.];
        let mut y = 40.;
        assert_eq!(visible_nav(&heights, 56., &mut y), 1..4);
        y = 999.;
        assert_eq!(visible_nav(&heights, 56., &mut y), 2..5);
        assert_eq!(y, 82.);
    }
    #[test]
    fn tree_name_click_selects_without_toggling() {
        let path = std::path::PathBuf::from("root/a");
        assert_eq!(
            tree_name_command(path.clone()),
            ViewerCommand::OpenFolder(path.clone())
        );
        assert_eq!(
            tree_toggle_command(NavGroup::Opened, path.clone()),
            ViewerCommand::ToggleBranch {
                group: NavGroup::Opened,
                path
            }
        );
    }
    #[test]
    fn should_expand_on_tree_click_only_when_closed_and_not_known_empty() {
        assert!(super::should_expand_on_tree_click(false, false, false));
        assert!(super::should_expand_on_tree_click(false, true, false));
        assert!(!super::should_expand_on_tree_click(false, true, true));
        assert!(!super::should_expand_on_tree_click(true, false, false));
        assert!(!super::should_expand_on_tree_click(true, true, false));
    }
    #[test]
    fn reveal_nav_offset_pins_active_below_sticky_header() {
        let root = PathBuf::from("root");
        let mut rows = vec![
            NavRow::Heading(NavGroup::Opened), // 0: y=0..36
            NavRow::Root {
                group: NavGroup::Opened,
                index: 0,
                path: root.clone(),
            }, // 1: y=36..64
            NavRow::Folder {
                group: NavGroup::Opened,
                origin: root.clone(),
                path: root.join("d1"),
                depth: 1,
            }, // 2: y=64..92
        ];
        // Siblings pushing active row far down
        for i in 0..10 {
            rows.push(NavRow::Folder {
                group: NavGroup::Opened,
                origin: root.clone(),
                path: root.join(format!("d1/sib{i}")),
                depth: 2,
            });
        }
        let active_idx = rows.len();
        rows.push(NavRow::Folder {
            group: NavGroup::Opened,
            origin: root.clone(),
            path: root.join("d1/target"),
            depth: 2,
        });
        let heights: Vec<_> = rows.iter().map(NavRow::height).collect();
        let y: f32 = heights.iter().take(active_idx).sum();
        // Ancestors [0 (36), 1 (28), 2 (28)] total 92px; target sits right below them
        let offset = super::reveal_nav_offset(&rows, &heights, active_idx, y, 7);
        assert_eq!(offset, y - 92.);
        let sticky_h = super::sticky_nav_height(&rows, &heights, offset, 7, Some(active_idx));
        assert_eq!(sticky_h, 92.);
        assert_eq!(y - offset, sticky_h);

        // Near top of tree, clamps cleanly to 0
        assert_eq!(super::reveal_nav_offset(&rows, &heights, 2, 64., 7), 0.);
    }
    #[test]
    fn find_active_nav_index_returns_matching_row() {
        let root = PathBuf::from("root");
        let child = PathBuf::from("root/a");
        let rows = vec![
            NavRow::Heading(NavGroup::Favorites),
            NavRow::Root {
                group: NavGroup::Favorites,
                index: 0,
                path: root.clone(),
            },
            NavRow::Break,
            NavRow::Heading(NavGroup::Opened),
            NavRow::Root {
                group: NavGroup::Opened,
                index: 0,
                path: root.clone(),
            },
            NavRow::Folder {
                group: NavGroup::Opened,
                origin: root.clone(),
                path: child.clone(),
                depth: 1,
            },
        ];
        assert_eq!(
            find_active_nav_index(&rows, NavGroup::Favorites, &root, &root),
            Some(1)
        );
        assert_eq!(
            find_active_nav_index(&rows, NavGroup::Opened, &root, &child),
            Some(5)
        );
        assert_eq!(
            find_active_nav_index(&rows, NavGroup::Favorites, &root, &child),
            None
        );
    }
    #[test]
    fn sticky_nav_items_tracks_ancestors_active_and_truncates_with_ellipsis() {
        use super::StickyNavItem::{Ellipsis, Row};
        let root = PathBuf::from("root");
        let rows = vec![
            NavRow::Heading(NavGroup::Opened), // 0: y=0..36
            NavRow::Root {
                group: NavGroup::Opened,
                index: 0,
                path: root.clone(),
            }, // 1: y=36..64
            NavRow::Folder {
                group: NavGroup::Opened,
                origin: root.clone(),
                path: root.join("d1"),
                depth: 1,
            }, // 2: y=64..92
            NavRow::Folder {
                group: NavGroup::Opened,
                origin: root.clone(),
                path: root.join("d1/d2"),
                depth: 2,
            }, // 3: y=92..120
            NavRow::Folder {
                group: NavGroup::Opened,
                origin: root.clone(),
                path: root.join("d1/d2/d3"),
                depth: 3,
            }, // 4: y=120..148
            NavRow::Folder {
                group: NavGroup::Opened,
                origin: root.clone(),
                path: root.join("d1/d2/d3/d4"),
                depth: 4,
            }, // 5: y=148..176
            NavRow::Folder {
                group: NavGroup::Opened,
                origin: root.clone(),
                path: root.join("d1/d2/d3/d4/d5"),
                depth: 5,
            }, // 6: y=176..204
            NavRow::Folder {
                group: NavGroup::Opened,
                origin: root.clone(),
                path: root.join("d1/d2/d3/d4/d5/d6"),
                depth: 6,
            }, // 7: y=204..232
            NavRow::Folder {
                group: NavGroup::Opened,
                origin: root.clone(),
                path: root.join("d1/d2/d3/d4/d5/d6_sib"),
                depth: 6,
            }, // 8: y=232..260
        ];
        let heights: Vec<_> = rows.iter().map(NavRow::height).collect();
        assert!(super::sticky_nav_items(&rows, &heights, 0., 7, None).is_empty());
        assert_eq!(
            super::sticky_nav_items(&rows, &heights, 40., 7, None),
            vec![Row(0)]
        );
        assert_eq!(
            super::sticky_nav_items(&rows, &heights, 100., 7, None),
            vec![Row(0), Row(1), Row(2)]
        );
        // Active folder scrolled past above its sibling stays pinned
        assert_eq!(
            super::sticky_nav_items(&rows, &heights, 240., 7, Some(7)),
            vec![Row(0), Row(1), Ellipsis, Row(4), Row(5), Row(6), Row(7)]
        );
    }
}
