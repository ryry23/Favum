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
