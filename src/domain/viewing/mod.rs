mod display_unit;
pub(crate) use display_unit::{
    DisplayUnit, display_units, is_last_unit, navigate, unit_index, unit_start,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum DisplayMode {
    #[default]
    Single,
    /// 見開き（右→左）。先の画像を右に置く。
    ToLeft,
    /// 見開き（左→右）。先の画像を左に置く。
    ToRight,
}
impl DisplayMode {
    pub(crate) fn is_spread(self) -> bool {
        matches!(self, Self::ToLeft | Self::ToRight)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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
