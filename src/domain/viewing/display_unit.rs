use super::{Direction, DisplayMode};
use crate::domain::image::ImageMetadata;
use std::ops::Range;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DisplayUnit {
    pub images: Range<usize>,
}

pub(crate) fn display_units(mode: DisplayMode, metadata: &[ImageMetadata]) -> Vec<DisplayUnit> {
    let mut units = Vec::new();
    let mut i = 0;
    while i < metadata.len() {
        let pair = mode.is_spread()
            && i > 0
            && metadata[i].is_portrait()
            && metadata.get(i + 1).is_some_and(|m| m.is_portrait());
        let end = i + if pair { 2 } else { 1 };
        units.push(DisplayUnit { images: i..end });
        i = end;
    }
    units
}
pub(crate) fn unit_index(units: &[DisplayUnit], selected: usize) -> Option<usize> {
    let index = units.partition_point(|u| u.images.end <= selected);
    units
        .get(index)
        .filter(|u| u.images.contains(&selected))
        .map(|_| index)
}
pub(crate) fn unit_start(units: &[DisplayUnit], selected: usize) -> Option<usize> {
    unit_index(units, selected).map(|i| units[i].images.start)
}
pub(crate) fn is_last_unit(units: &[DisplayUnit], selected: usize) -> bool {
    unit_index(units, selected).is_some_and(|i| i + 1 == units.len())
}
pub(crate) fn navigate(
    units: &[DisplayUnit],
    selected: usize,
    direction: Direction,
) -> Option<usize> {
    let current = unit_index(units, selected)?;
    let next = super::loop_index(current, units.len(), direction)?;
    Some(units[next].images.start)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn portrait() -> ImageMetadata {
        ImageMetadata {
            width: 400,
            height: 600,
        }
    }
    #[test]
    fn cover_pairs_last_image_and_reverse_navigation() {
        let units = display_units(DisplayMode::ToLeft, &[portrait(); 6]);
        assert_eq!(
            units.iter().map(|u| u.images.clone()).collect::<Vec<_>>(),
            vec![0..1, 1..3, 3..5, 5..6]
        );
        assert_eq!(navigate(&units, 4, Direction::Previous), Some(1));
        assert_eq!(navigate(&units, 5, Direction::Next), Some(0));
        assert_eq!(navigate(&units, 0, Direction::Previous), Some(5));
        let paired = display_units(DisplayMode::ToLeft, &[portrait(); 5]);
        assert_eq!(
            paired,
            display_units(DisplayMode::ToRight, &[portrait(); 5])
        );
        assert_eq!(navigate(&paired, 0, Direction::Previous), Some(3));
        assert_eq!(navigate(&paired, 4, Direction::Next), Some(0));
        assert_eq!(navigate(&[], 0, Direction::Next), None);
        assert_eq!(unit_start(&units, 4), Some(3));
        assert!(is_last_unit(&units, 5));
        assert!(!is_last_unit(&units, 4));
    }
    #[test]
    fn mixed_shapes_and_single_mode() {
        let metadata = [
            portrait(),
            portrait(),
            ImageMetadata::default(),
            portrait(),
            portrait(),
        ];
        let units = display_units(DisplayMode::ToLeft, &metadata);
        assert_eq!(
            units.iter().map(|u| u.images.clone()).collect::<Vec<_>>(),
            vec![0..1, 1..2, 2..3, 3..5]
        );
        assert_eq!(display_units(DisplayMode::Single, &metadata).len(), 5);
    }
}
