use super::super::*;
use super::strip::StripState;
use pixhive_application::viewing::NavGroup;

pub(super) const CARD_W: f32 = 200.;
pub(super) const CARD_H: f32 = 125.;
pub(super) const CARD_GAP: f32 = 12.;
pub(super) const INDICATOR_W: f32 = 96.;
pub(super) const INDICATOR_H: f32 = 3.;
pub(super) const MAX_CONTENT_W: f32 = 1200.;
pub(super) const SIDE_PAD: f32 = 32.;

#[derive(Default)]
pub(crate) struct HomeState {
    pub favorites: StripState,
    pub opened: StripState,
}

impl HomeState {
    pub fn strip_mut(&mut self, group: NavGroup) -> &mut StripState {
        match group {
            NavGroup::Favorites => &mut self.favorites,
            NavGroup::Opened => &mut self.opened,
        }
    }

    pub fn strip(&self, group: NavGroup) -> &StripState {
        match group {
            NavGroup::Favorites => &self.favorites,
            NavGroup::Opened => &self.opened,
        }
    }

    pub fn handle_mouse_move(&mut self, x: f32) -> bool {
        let a = self.favorites.move_drag(x);
        let b = self.opened.move_drag(x);
        a || b
    }

    pub fn handle_mouse_up(&mut self) -> Option<NavGroup> {
        if self.favorites.end_drag() {
            return Some(NavGroup::Favorites);
        }
        if self.opened.end_drag() {
            return Some(NavGroup::Opened);
        }
        None
    }
}

pub(super) fn section_heading(title: &'static str) -> Div {
    div()
        .text_sm()
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(theme::TEXT_HOME_HEADING))
        .mb(px(12.))
        .child(title)
}
