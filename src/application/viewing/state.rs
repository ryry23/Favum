use crate::domain::image::ImageMetadata;
use crate::domain::viewing::{Direction, DisplayMode, DisplayUnit, navigate, unit_index};

#[derive(Default)]
pub(crate) struct ViewerState {
    pub selected: Option<usize>,
    pub viewing: bool,
    pub display_mode: DisplayMode,
    pub units: Option<Vec<DisplayUnit>>,
    pub metadata_pending: bool,
    pub metadata: Vec<ImageMetadata>,
}
impl ViewerState {
    pub fn current_unit(&self, count: usize) -> Option<DisplayUnit> {
        let selected = self.selected.filter(|i| *i < count)?;
        if self.display_mode == DisplayMode::Spread {
            if let Some(units) = &self.units {
                return unit_index(units, selected).map(|i| units[i].clone());
            }
        }
        Some(DisplayUnit {
            images: selected..selected + 1,
        })
    }
    pub fn navigate(&mut self, count: usize, direction: Direction) {
        if count == 0 {
            return;
        }
        let selected = self.selected.unwrap_or(0);
        if self.viewing && self.display_mode == DisplayMode::Spread {
            if let Some(units) = &self.units {
                self.selected = navigate(units, selected, direction);
            }
        } else {
            self.selected = Some(match direction {
                Direction::Next => (selected + 1).min(count - 1),
                Direction::Previous => selected.saturating_sub(1),
            });
        }
    }
}
