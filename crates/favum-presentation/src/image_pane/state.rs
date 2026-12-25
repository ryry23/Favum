use super::super::image_cache::CachedAnimation;
use super::super::*;

const WHEEL_COOLDOWN_MS: u128 = 100;

pub(super) struct SlotAnimation {
    pub(super) request: favum_application::loading::ImageRequest,
    pub(super) animation: Arc<CachedAnimation>,
    pub(super) index: usize,
    pub(super) next_at: Instant,
    /// Cached `RenderImage`s for frames 1..N (frame 0 reuses `ImageCache`).
    pub(super) images: Vec<Option<Arc<RenderImage>>>,
}

impl SlotAnimation {
    pub(super) fn frame_count(&self) -> usize {
        1 + self.animation.frames.len()
    }

    pub(super) fn delay_ms(&self, index: usize) -> u32 {
        if index == 0 {
            self.animation.first_delay_ms
        } else {
            self.animation.frames[index - 1].delay_ms
        }
    }

    pub(super) fn current_image(&self) -> Option<Arc<RenderImage>> {
        if self.index == 0 {
            None
        } else {
            self.images[self.index - 1].clone()
        }
    }

    pub(super) fn release_images(&mut self, window: &mut Window) {
        for slot in &mut self.images {
            if let Some(image) = slot.take() {
                let _ = window.drop_image(image);
            }
        }
    }
}

pub(crate) struct ImagePane {
    pub(super) clicks: window::ImageClicks,
    pub(super) direction: Direction,
    pub(super) wheel_step: Option<Instant>,
    pub(super) wheel_input: Option<Instant>,
    pub(super) wheel_sum: f32,
    pub(super) media_frame: Option<MediaFrame>,
    pub(super) media_frame_ratio: Option<f32>,
    pub(super) media_click: bool,
    pub(super) media_click_toggled: bool,
    pub(super) animations: Vec<SlotAnimation>,
    pub(super) anim_task: Option<Task<()>>,
    pub(super) anim_wake_at: Option<Instant>,
}

impl Default for ImagePane {
    fn default() -> Self {
        Self {
            clicks: Default::default(),
            direction: Direction::Next,
            wheel_step: None,
            wheel_input: None,
            wheel_sum: 0.,
            media_frame: None,
            media_frame_ratio: None,
            media_click: false,
            media_click_toggled: false,
            animations: Vec::new(),
            anim_task: None,
            anim_wake_at: None,
        }
    }
}

impl ImagePane {
    pub fn clear_animations(&mut self, window: &mut Window) {
        self.anim_task = None;
        self.anim_wake_at = None;
        for mut slot in self.animations.drain(..) {
            slot.release_images(window);
        }
    }

    pub(super) fn sync_animations(
        &mut self,
        displayed: &[favum_application::loading::ImageRequest],
        displayed_animations: Vec<(
            favum_application::loading::ImageRequest,
            Arc<CachedAnimation>,
        )>,
        now: Instant,
        window: &mut Window,
    ) -> (
        Vec<(favum_application::loading::ImageRequest, Arc<RenderImage>)>,
        Option<Instant>,
    ) {
        let mut i = 0;
        while i < self.animations.len() {
            if !displayed.contains(&self.animations[i].request) {
                let mut removed = self.animations.swap_remove(i);
                removed.release_images(window);
            } else {
                i += 1;
            }
        }
        for (request, animation) in displayed_animations {
            if self.animations.iter().any(|s| s.request == request) {
                continue;
            }
            if !animation.frames.is_empty() {
                let delay =
                    std::time::Duration::from_millis(animation.first_delay_ms.max(20) as u64);
                let extra_count = animation.frames.len();
                self.animations.push(SlotAnimation {
                    request,
                    animation,
                    index: 0,
                    next_at: now + delay,
                    images: vec![None; extra_count],
                });
            }
        }
        let mut animated_images = Vec::new();
        for slot in &mut self.animations {
            if now >= slot.next_at {
                slot.index = (slot.index + 1) % slot.frame_count();
                let delay =
                    std::time::Duration::from_millis(slot.delay_ms(slot.index).max(20) as u64);
                slot.next_at = now + delay;
                if slot.index >= 1 {
                    let image_slot = &mut slot.images[slot.index - 1];
                    if image_slot.is_none() {
                        let frame = &slot.animation.frames[slot.index - 1];
                        *image_slot = super::super::ui::render_image(
                            frame.size[0],
                            frame.size[1],
                            frame.rgba.clone(),
                        );
                    }
                }
            }
            if let Some(img) = slot.current_image() {
                animated_images.push((slot.request.clone(), img));
            }
        }
        let earliest_next = self.animations.iter().map(|s| s.next_at).min();
        (animated_images, earliest_next)
    }

    pub(super) fn needs_anim_timer(&self, wake_at: Instant) -> bool {
        self.anim_wake_at.is_none_or(|prev| prev != wake_at)
    }

    pub(super) fn set_anim_timer(&mut self, wake_at: Instant, task: Task<()>) {
        self.anim_wake_at = Some(wake_at);
        self.anim_task = Some(task);
    }

    pub(super) fn clear_anim_timer(&mut self) {
        self.anim_wake_at = None;
        self.anim_task = None;
    }

    pub fn clear_media_frame(&mut self, window: &mut Window) {
        self.media_frame_ratio = None;
        if let Some((_, image)) = self.media_frame.take() {
            let _ = window.drop_image(image);
        }
    }

    pub(crate) fn reset_clicks(&mut self) {
        self.clicks = Default::default();
        self.media_click_toggled = false;
    }

    pub(crate) fn reset_media_click(&mut self) {
        self.clicks = Default::default();
        self.media_click = false;
        self.media_click_toggled = false;
    }

    pub(crate) fn set_direction(&mut self, direction: Direction) {
        self.direction = direction;
    }

    pub(crate) fn begin_media_click(&mut self) {
        self.media_click = true;
        self.media_click_toggled = false;
    }

    pub(crate) fn cancel_media_click(&mut self) {
        self.media_click = false;
    }

    pub(crate) fn take_media_click(&mut self) -> bool {
        let clicked = std::mem::replace(&mut self.media_click, false);
        if clicked {
            self.media_click_toggled = true;
        }
        clicked
    }

    pub(crate) fn take_media_click_toggled(&mut self) -> bool {
        std::mem::replace(&mut self.media_click_toggled, false)
    }

    pub(crate) fn should_toggle_maximize(&mut self, in_band: bool, click_count: usize) -> bool {
        self.clicks.should_toggle(in_band, click_count)
    }

    pub(crate) fn step_wheel(&mut self, now: Instant, y: f32, precise: bool) -> bool {
        if self
            .wheel_input
            .is_none_or(|t| now.duration_since(t).as_millis() > 250)
            || self.wheel_sum.signum() != y.signum()
        {
            self.wheel_sum = 0.;
        }
        self.wheel_input = Some(now);
        if self
            .wheel_step
            .is_some_and(|t| now.duration_since(t).as_millis() < WHEEL_COOLDOWN_MS)
        {
            self.wheel_sum = 0.;
            return false;
        }
        self.wheel_sum += y;
        if precise && self.wheel_sum.abs() < 40. {
            return false;
        }
        self.wheel_sum = 0.;
        self.wheel_step = Some(now);
        true
    }

    pub(crate) fn cached_media_frame(
        &self,
        generation: u64,
        frame_id: u64,
    ) -> Option<Arc<RenderImage>> {
        self.media_frame
            .as_ref()
            .filter(|(id, _)| *id == (generation, frame_id))
            .map(|(_, image)| image.clone())
    }

    pub(crate) fn retained_media_frame(&self) -> Option<(f32, Arc<RenderImage>)> {
        let (_, image) = self.media_frame.as_ref()?;
        let ratio = self.media_frame_ratio.unwrap_or(1.);
        Some((ratio, image.clone()))
    }

    pub(crate) fn replace_media_frame(
        &mut self,
        key: (u64, u64),
        ratio: f32,
        image: Arc<RenderImage>,
    ) -> Option<Arc<RenderImage>> {
        self.media_frame_ratio = Some(ratio);
        self.media_frame.replace((key, image)).map(|(_, old)| old)
    }
}

impl EventEmitter<ViewerCommand> for ImagePane {}

#[derive(Clone, Copy)]
pub(crate) struct Placement {
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
}

pub(super) fn viewing_preview(
    viewing: bool,
    preview: &[favum_application::loading::ImageRequest],
) -> bool {
    viewing && !preview.is_empty()
}

pub(crate) fn in_maximize_band(x: f32, width: f32) -> bool {
    width > 0. && (0.0..=width).contains(&x)
}

pub(crate) fn horizontal_command(key: &str, to_left: bool) -> ViewerCommand {
    match (to_left, key) {
        (true, "left") | (false, "right") => ViewerCommand::Next,
        _ => ViewerCommand::Previous,
    }
}

#[cfg(test)]
mod input_tests {
    use super::{ImagePane, ViewerCommand, horizontal_command, in_maximize_band};
    use std::time::{Duration, Instant};
    #[test]
    fn wheel_steps_after_cooldown() {
        let mut pane = ImagePane::default();
        let start = Instant::now();
        assert!(pane.step_wheel(start, -3., false));
        assert!(!pane.step_wheel(start + Duration::from_millis(99), -3., false));
        assert!(pane.step_wheel(start + Duration::from_millis(100), -3., false));
    }
    #[test]
    fn maximize_covers_the_content_width() {
        assert!(in_maximize_band(0., 1000.));
        assert!(in_maximize_band(149., 1000.));
        assert!(in_maximize_band(500., 1000.));
        assert!(in_maximize_band(850., 1000.));
        assert!(in_maximize_band(1000., 1000.));
        assert!(!in_maximize_band(-0.1, 1000.));
        assert!(!in_maximize_band(1000.1, 1000.));
        assert!(!in_maximize_band(10., 0.));
    }
    #[test]
    fn right_to_left_viewing_reverses_horizontal_keys() {
        assert_eq!(horizontal_command("left", true), ViewerCommand::Next);
        assert_eq!(horizontal_command("right", true), ViewerCommand::Previous);
        assert_eq!(horizontal_command("left", false), ViewerCommand::Previous);
        assert_eq!(horizontal_command("right", false), ViewerCommand::Next);
    }

    #[test]
    fn media_double_click_reports_prior_toggle_once() {
        let mut pane = ImagePane::default();
        pane.begin_media_click();
        assert!(pane.take_media_click());
        assert!(!pane.take_media_click());
        assert!(pane.take_media_click_toggled());
        assert!(!pane.take_media_click_toggled());
    }

    #[test]
    fn reset_media_click_clears_prior_toggle() {
        let mut pane = ImagePane::default();
        pane.begin_media_click();
        assert!(pane.take_media_click());
        pane.reset_media_click();
        assert!(!pane.take_media_click_toggled());
    }
}
