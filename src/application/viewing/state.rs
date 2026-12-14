use crate::domain::image::ImageMetadata;
use crate::domain::viewing::{Direction, DisplayMode, DisplayUnit, navigate, unit_index};

#[derive(Default)]
pub(crate) struct ViewerState {
    pub selected: Option<usize>,
    pub viewing: bool,
    pub units: Option<Vec<DisplayUnit>>,
    pub metadata_pending: bool,
    pub metadata: Vec<ImageMetadata>,
}
impl ViewerState {
    pub fn current_unit(&self, mode: DisplayMode, count: usize) -> Option<DisplayUnit> {
        let selected = self.selected.filter(|i| *i < count)?;
        if mode == DisplayMode::Spread {
            if let Some(units) = &self.units {
                return unit_index(units, selected).map(|i| units[i].clone());
            }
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
        if self.viewing && mode == DisplayMode::Spread {
            if let Some(units) = &self.units {
                self.selected = navigate(units, selected, direction);
            }
        } else if self.viewing {
            self.selected = crate::domain::viewing::loop_index(selected, count, direction);
        } else {
            self.selected = Some(match direction {
                Direction::Next => (selected + 1).min(count - 1),
                Direction::Previous => selected.saturating_sub(1),
            });
        }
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
        let units = match mode {
            DisplayMode::Single => None,
            DisplayMode::Spread => match &self.units {
                Some(u) => Some(u),
                None => return vec![],
            },
        };
        let (center, len) = if let Some(u) = units {
            let Some(i) = unit_index(u, selected) else {
                return vec![];
            };
            (i, u.len())
        } else {
            (selected, count)
        };
        let mut result = Vec::new();
        let mut visited = vec![center];
        let mut add = |distance: usize, forward: bool| {
            let offset = if forward { distance } else { len - distance };
            let i = (center + offset) % len;
            if !visited.contains(&i) {
                visited.push(i);
                result.push(units.map_or(i..i + 1, |u| u[i].images.clone()));
            }
        };
        let forward = matches!(direction, Direction::Next);
        let radius = radius.min(len - 1);
        if radius > 0 {
            add(1, forward);
            add(1, !forward);
            for d in 2..=radius {
                add(d, forward);
            }
            for d in 2..=radius {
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
                .neighbors(DisplayMode::Spread, 5, Direction::Next, 5)
                .is_empty()
        );
        state.units = Some(crate::domain::viewing::display_units(
            DisplayMode::Spread,
            &[ImageMetadata {
                width: 2,
                height: 3,
            }; 5],
        ));
        assert_eq!(
            state.neighbors(DisplayMode::Spread, 5, Direction::Previous, 5),
            [3..5, 1..3]
        );
        state.selected = Some(4);
        assert_eq!(
            state.neighbors(DisplayMode::Spread, 5, Direction::Next, 5),
            [0..1, 1..3]
        );
    }
}
