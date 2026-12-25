use favum_domain::image::ImageMetadata;
use favum_domain::viewing::{
    Direction, DisplayMode, DisplayUnit, is_last_unit, navigate, unit_index, unit_start,
};

#[derive(Default)]
pub struct ViewerState {
    pub selected: Option<usize>,
    pub viewing: bool,
    pub units: Option<Vec<DisplayUnit>>,
    pub metadata_pending: bool,
    pub frames_settled: bool,
    pub metadata: Vec<ImageMetadata>,
}
impl ViewerState {
    pub fn current_unit(&self, mode: DisplayMode, count: usize) -> Option<DisplayUnit> {
        let selected = self.selected.filter(|i| *i < count)?;
        if mode.is_spread() {
            return self
                .units
                .as_ref()
                .and_then(|units| unit_index(units, selected).map(|i| units[i].clone()));
        }
        Some(DisplayUnit {
            images: selected..selected + 1,
        })
    }
    pub fn navigate(&mut self, mode: DisplayMode, count: usize, direction: Direction) {
        if count == 0 {
            return;
        }
        let selected = self.selected.unwrap_or(0);
        if self.viewing && mode.is_spread() {
            if let Some(units) = &self.units {
                self.selected = navigate(units, selected, direction);
            }
        } else if self.viewing {
            self.selected = favum_domain::viewing::loop_index(selected, count, direction);
        } else {
            self.selected = Some(match direction {
                Direction::Next => (selected + 1).min(count - 1),
                Direction::Previous => selected.saturating_sub(1),
            });
        }
    }
    pub fn seek_enabled(&self, mode: DisplayMode, count: usize) -> bool {
        if !self.viewing || count < 2 {
            return false;
        }
        if mode.is_spread() {
            self.units.as_ref().is_some_and(|units| units.len() > 1)
        } else {
            true
        }
    }
    pub fn seek_target(&self, mode: DisplayMode, count: usize, index: usize) -> Option<usize> {
        if !self.seek_enabled(mode, count) || index >= count {
            return None;
        }
        if mode.is_spread() {
            unit_start(self.units.as_ref()?, index)
        } else {
            Some(index)
        }
    }
    pub fn seek(&mut self, mode: DisplayMode, count: usize, index: usize) -> bool {
        let Some(target) = self.seek_target(mode, count, index) else {
            return false;
        };
        self.selected = Some(target);
        true
    }
    pub fn seek_progress(&self, mode: DisplayMode, count: usize) -> Option<(usize, bool)> {
        let selected = self.selected.filter(|i| *i < count)?;
        if mode.is_spread()
            && let Some(units) = &self.units
        {
            let start = unit_start(units, selected)?;
            return Some((start, is_last_unit(units, selected)));
        }
        Some((selected, selected + 1 == count))
    }
    pub fn preview_unit(
        &self,
        mode: DisplayMode,
        count: usize,
        index: usize,
    ) -> Option<DisplayUnit> {
        if index >= count {
            return None;
        }
        if mode.is_spread()
            && let Some(units) = &self.units
        {
            return unit_index(units, index).map(|i| units[i].clone());
        }
        Some(DisplayUnit {
            images: index..index + 1,
        })
    }
}

impl ViewerState {
    /// Circular neighbors in decode priority order. Never visit a short folder twice.
    pub fn neighbors(
        &self,
        mode: DisplayMode,
        count: usize,
        direction: Direction,
        radius: usize,
    ) -> Vec<std::ops::Range<usize>> {
        let Some(selected) = self.selected.filter(|&i| self.viewing && i < count) else {
            return vec![];
        };
        let units = if mode.is_spread() {
            match &self.units {
                Some(u) => Some(u),
                None => return vec![],
            }
        } else {
            None
        };
        let (center, len) = if let Some(u) = units {
            let Some(i) = unit_index(u, selected) else {
                return vec![];
            };
            (i, u.len())
        } else {
            (selected, count)
        };
        let radius = radius.min(len - 1);
        let mut result = Vec::with_capacity((radius * 2).min(len - 1));
        if radius > 0 {
            let max_first = radius;
            let max_second = radius.min(len.saturating_sub(1 + max_first));
            let mut add = |distance: usize, forward: bool| {
                let offset = if forward { distance } else { len - distance };
                let i = (center + offset) % len;
                result.push(units.map_or(i..i + 1, |u| u[i].images.clone()));
            };
            let forward = matches!(direction, Direction::Next);
            add(1, forward);
            if max_second >= 1 {
                add(1, !forward);
            }
            for d in 2..=max_first {
                add(d, forward);
            }
            for d in 2..=max_second {
                add(d, !forward);
            }
        }
        result
    }
}

#[cfg(test)]
mod neighbor_tests {
    use super::*;
    #[test]
    fn direction_wraps_and_short_spreads_are_unique() {
        let mut state = ViewerState {
            viewing: true,
            selected: Some(0),
            ..Default::default()
        };
        let starts = |d| {
            state
                .neighbors(DisplayMode::Single, 13, d, 5)
                .into_iter()
                .map(|r| r.start)
                .collect::<Vec<_>>()
        };
        assert_eq!(starts(Direction::Next), [1, 12, 2, 3, 4, 5, 11, 10, 9, 8]);
        assert_eq!(
            starts(Direction::Previous),
            [12, 1, 11, 10, 9, 8, 2, 3, 4, 5]
        );
        assert!(
            state
                .neighbors(DisplayMode::Single, 1, Direction::Next, 5)
                .is_empty()
        );
        assert!(
            state
                .neighbors(DisplayMode::ToLeft, 5, Direction::Next, 5)
                .is_empty()
        );
        state.units = Some(favum_domain::viewing::display_units(
            DisplayMode::ToLeft,
            true,
            &[ImageMetadata {
                width: 2,
                height: 3,
            }; 5],
        ));
        assert_eq!(
            state.neighbors(DisplayMode::ToLeft, 5, Direction::Previous, 5),
            [3..5, 1..3]
        );
        state.selected = Some(4);
        assert_eq!(
            state.neighbors(DisplayMode::ToLeft, 5, Direction::Next, 5),
            [0..1, 1..3]
        );
    }
    #[test]
    fn seek_snaps_to_the_display_unit_and_stops_at_the_ends() {
        let mut state = ViewerState {
            viewing: true,
            selected: Some(2),
            units: Some(favum_domain::viewing::display_units(
                DisplayMode::ToLeft,
                true,
                &[ImageMetadata {
                    width: 2,
                    height: 3,
                }; 6],
            )),
            ..Default::default()
        };
        assert!(state.seek(DisplayMode::ToLeft, 6, 4));
        assert_eq!(state.selected, Some(3));
        assert_eq!(
            state.seek_progress(DisplayMode::ToLeft, 6),
            Some((3, false))
        );
        assert!(state.seek(DisplayMode::ToLeft, 6, 5));
        assert_eq!(state.selected, Some(5));
        assert_eq!(state.seek_progress(DisplayMode::ToLeft, 6), Some((5, true)));
        assert!(!state.seek(DisplayMode::ToLeft, 6, 6));
        assert_eq!(
            state
                .preview_unit(DisplayMode::ToLeft, 6, 4)
                .unwrap()
                .images,
            3..5
        );
        state.units = None;
        assert!(!state.seek_enabled(DisplayMode::ToLeft, 6));
        assert!(state.seek_enabled(DisplayMode::Single, 6));
        assert!(state.seek(DisplayMode::Single, 6, 0));
        assert_eq!(state.selected, Some(0));
        assert!(!state.seek_enabled(DisplayMode::Single, 1));
    }
    #[test]
    fn current_unit_waits_for_spread_units() {
        let mut state = ViewerState {
            viewing: true,
            selected: Some(1),
            units: None,
            ..Default::default()
        };
        assert_eq!(
            state.current_unit(DisplayMode::Single, 4).map(|u| u.images),
            Some(1..2)
        );
        assert!(state.current_unit(DisplayMode::ToLeft, 4).is_none());
        assert!(state.current_unit(DisplayMode::ToRight, 4).is_none());
        state.units = Some(favum_domain::viewing::display_units(
            DisplayMode::ToLeft,
            true,
            &[ImageMetadata {
                width: 2,
                height: 3,
            }; 4],
        ));
        assert_eq!(
            state.current_unit(DisplayMode::ToLeft, 4).map(|u| u.images),
            Some(1..3)
        );
    }
}
