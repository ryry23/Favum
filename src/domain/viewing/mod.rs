mod display_unit;
pub(crate) use display_unit::{DisplayUnit, display_units, navigate, unit_index};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum DisplayMode {
    #[default]
    Single,
    Spread,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Direction {
    Next,
    Previous,
}

pub(crate) fn loop_index(index: usize, count: usize, direction: Direction) -> Option<usize> {
    if index >= count {
        return None;
    }
    Some(match direction {
        Direction::Next => (index + 1) % count,
        Direction::Previous => index.checked_sub(1).unwrap_or(count - 1),
    })
}
