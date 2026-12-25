use super::layout::{Control, FooterRect, MediaLayout};
use super::*;
use std::time::Duration;

#[derive(Default)]
pub(super) struct VolumePopup {
    shown: Option<Instant>,
    hide_token: u64,
    wheel: f32,
    hover: bool,
    drag: bool,
    control_hover: Option<Control>,
}

impl EventEmitter<ViewerCommand> for VolumePopup {}

impl VolumePopup {
    pub(super) fn is_dragging(&self) -> bool {
        self.drag
    }
    pub(super) fn begin_drag(&mut self) {
        self.drag = true;
    }
    pub(super) fn finish_drag(&mut self, hover: bool) {
        self.drag = false;
        self.hover = hover;
    }
    pub(super) fn control_hover(&self) -> Option<Control> {
        self.control_hover
    }
    pub(super) fn update_hover(&mut self, hover: Option<Control>, volume: bool) -> bool {
        if self.control_hover != hover || self.hover != volume {
            self.control_hover = hover;
            self.hover = volume;
            true
        } else {
            false
        }
    }
    pub(super) fn reveal(&mut self) -> u64 {
        self.shown = Some(Instant::now());
        self.hide_token = self.hide_token.wrapping_add(1);
        self.hide_token
    }
    pub(super) fn clear_if_token(&mut self, token: u64) -> bool {
        if self.hide_token == token {
            self.shown = None;
            true
        } else {
            false
        }
    }
    pub(super) fn wheel_steps(&mut self, y: f32, precise: bool) -> i32 {
        layout::thumbnail_scroll_steps(&mut self.wheel, y, precise)
    }
    pub(super) fn visible(&self, viewing_media: bool, menu_open: bool) -> bool {
        viewing_media
            && !menu_open
            && (self.drag
                || self.hover
                || self.shown.is_some_and(|at| {
                    Instant::now().duration_since(at)
                        < Duration::from_millis(layout::VOLUME_HIDE_MS)
                }))
    }
    pub(super) fn hide(&mut self) {
        self.shown = None;
        self.wheel = 0.;
        self.drag = false;
        self.hover = false;
        self.control_hover = None;
    }
}

impl Viewer {
    pub(super) fn volume_visible(&self, cx: &App) -> bool {
        self.volume.read(cx).visible(
            self.service.view_model().viewing_media(),
            self.menu.is_some(),
        )
    }
    pub(super) fn reveal_volume(&mut self, cx: &mut Context<Self>) {
        let token = self.volume.update(cx, |v, _| v.reveal());
        cx.notify();
        let volume = self.volume.clone();
        cx.spawn(async move |view, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(layout::VOLUME_HIDE_MS))
                .await;
            let cleared = volume.update(cx, |v, _| v.clear_if_token(token));
            if cleared {
                let _ = view.update(cx, |_, cx| cx.notify());
            }
        })
        .detach();
    }
    pub(super) fn hide_volume(&mut self, cx: &mut Context<Self>) {
        self.volume.update(cx, |v, _| v.hide());
    }

    fn enabled(&self, c: Control) -> bool {
        match c {
            Control::Previous => self
                .service
                .view_model()
                .can_step_media(Direction::Previous),
            Control::Next => self.service.view_model().can_step_media(Direction::Next),
            Control::Play => {
                self.service.view_model().media().ready
                    && self.service.view_model().media().error.is_none()
            }
            Control::Speaker => true,
        }
    }
    pub(super) fn controls(&self, f: FooterRect) -> MediaLayout {
        layout::media_layout(f, self.service.view_model().media().duration)
    }
    pub(super) fn media_pointer(
        &mut self,
        p: Point<Pixels>,
        left_pressed: bool,
        f: FooterRect,
        shown: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.service.view_model().viewing_media()
            || self.menu.is_some()
            || self.service.view_model().is_picking()
        {
            return false;
        }
        let m = self.controls(f);
        let (x, y) = (f32::from(p.x), f32::from(p.y));
        if self.volume.read(cx).is_dragging() {
            if left_pressed {
                self.command(ViewerCommand::SetVolume(m.volume_at(y)), cx);
                return true;
            }
            self.volume.update(cx, |v, _| {
                v.finish_drag(m.in_popup(x, y));
            });
            cx.notify();
        }
        let seek_drag = self.seek.read(cx).is_dragging();
        let hover = if shown && !seek_drag && f.contains(x, y) {
            m.hit(x, y).filter(|c| self.enabled(*c))
        } else {
            None
        };
        let volume = hover == Some(Control::Speaker)
            || (!seek_drag && self.volume_visible(cx) && m.in_popup(x, y));
        let changed = self.volume.update(cx, |v, _| v.update_hover(hover, volume));
        if changed {
            cx.notify();
        }
        false
    }
    pub(super) fn media_down(
        &mut self,
        p: Point<Pixels>,
        f: FooterRect,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.service.view_model().viewing_media() || self.service.view_model().is_picking() {
            return false;
        }
        let m = self.controls(f);
        let (x, y) = (f32::from(p.x), f32::from(p.y));
        if self.volume_visible(cx) && m.in_popup(x, y) && y < f.top {
            self.volume.update(cx, |v, _| v.begin_drag());
            self.image_pane.update(cx, |p, _| p.set_media_click(false));
            self.command(ViewerCommand::SetVolume(m.volume_at(y)), cx);
            return true;
        }
        if !f.contains(x, y) {
            return false;
        }
        let Some(c) = m.hit(x, y) else {
            return false;
        };
        self.image_pane.update(cx, |p, _| p.reset_media_click());
        if self.enabled(c) {
            let command = match c {
                Control::Previous => ViewerCommand::StepMedia(Direction::Previous),
                Control::Next => ViewerCommand::StepMedia(Direction::Next),
                Control::Play => ViewerCommand::TogglePlayback,
                Control::Speaker => ViewerCommand::ToggleMute,
            };
            self.command(command, cx);
            self.seek.update(cx, |s, _| s.set_revealed(f.floating));
        }
        true
    }
    pub(super) fn attach_controls(
        &self,
        mut root: Stateful<Div>,
        f: FooterRect,
        cx: &App,
    ) -> Stateful<Div> {
        let m = self.controls(f);
        let media = self.service.view_model().media();
        let control_hover = self.volume.read(cx).control_hover();
        let y = m.track.center;
        root = self.attach_control_buttons(root, &m, media, control_hover, y);
        if m.time_width > 0. {
            root = root.child(media_time_label(&m, media.position, media.duration, y));
        }
        if self.volume_visible(cx) {
            root = attach_volume_popup_slider(root, &m, f.top, media.volume);
        }
        root
    }

    fn attach_control_buttons(
        &self,
        mut root: Stateful<Div>,
        m: &MediaLayout,
        media: &favum_application::ports::MediaSnapshot,
        control_hover: Option<Control>,
        y: f32,
    ) -> Stateful<Div> {
        for (c, icon) in [
            (Control::Previous, "\u{e892}"),
            (
                Control::Play,
                if media.playing {
                    "\u{e769}"
                } else {
                    "\u{e768}"
                },
            ),
            (Control::Next, "\u{e893}"),
            (
                Control::Speaker,
                if media.volume > 0. {
                    "\u{e767}"
                } else {
                    "\u{e74f}"
                },
            ),
        ] {
            let enabled = self.enabled(c);
            let over = control_hover == Some(c) && enabled;
            let w = m.button.min(28.);
            let (id, tip_label) = control_meta(c, media.playing, media.volume);
            let mut button = div()
                .id(id)
                .absolute()
                .left(px(m.center(c) - w / 2.))
                .top(px(y - w / 2.))
                .w(px(w))
                .h(px(w))
                .flex()
                .items_center()
                .justify_center()
                .font_family(theme::FONT_ICON)
                .text_size(px(15f32.min(w)))
                .text_color(rgb(if enabled {
                    theme::text_volume_button()
                } else {
                    theme::text_volume_button_disabled()
                }));
            if enabled {
                button = button
                    .cursor_pointer()
                    .tooltip(move |_, cx| ui::tip_view(tip_label, cx));
            }
            if over {
                button = button
                    .rounded(px(theme::RADIUS_SM))
                    .bg(rgb(theme::bg_volume_active()));
            }
            root = root.child(button.child(icon));
        }
        root
    }
    pub(super) fn attach_time_preview(
        &self,
        root: Stateful<Div>,
        f: FooterRect,
        cx: &App,
    ) -> Stateful<Div> {
        let track = self.controls(f).track;
        let ratio = track.ratio(self.seek.read(cx).pointer_x());
        let x = track.left + ratio * track.width;
        let text =
            layout::format_duration(f64::from(ratio) * self.service.view_model().media().duration);
        let width = text.len() as f32 * 8. + 16.;
        let left = layout::preview_left(x, width, track.left, track.width);
        let bottom = f.top - 8.;
        root.child(
            div()
                .absolute()
                .left(px(x.round()))
                .top(px(bottom))
                .w(px(1.))
                .h(px(track.center - bottom))
                .bg(rgb(theme::bg_volume_fill())),
        )
        .child(
            div()
                .absolute()
                .left(px(x - 3.))
                .top(px(track.center - 3.))
                .size(px(6.))
                .rounded_full()
                .bg(rgba(theme::bg_volume_track())),
        )
        .child(
            ui::tooltip()
                .absolute()
                .left(px(left))
                .top(px(bottom - 24.))
                .w(px(width))
                .h(px(24.))
                .flex()
                .items_center()
                .justify_center()
                .child(text),
        )
    }
}

fn media_time_label(m: &MediaLayout, position: f64, duration: f64, y: f32) -> Div {
    let label = format!(
        "{} / {}",
        layout::format_duration(position),
        layout::format_duration(duration)
    );
    div()
        .absolute()
        .left(px(m.speaker
            - m.button * 0.5
            - layout::MEDIA_TIME_SPEAKER_GAP
            - m.time_width))
        .top(px(y - 11.))
        .w(px(m.time_width))
        .h(px(22.))
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(12.))
        .text_color(rgb(theme::text_dim()))
        .whitespace_nowrap()
        .child(label)
}

fn attach_volume_popup_slider(
    mut root: Stateful<Div>,
    m: &MediaLayout,
    footer_top: f32,
    volume: f32,
) -> Stateful<Div> {
    let (top, h) = m.slider();
    let fill = h * volume;
    let x = m.speaker;
    root = root.child(
        ui::popup()
            .absolute()
            .left(px(x - 14.))
            .top(px(m.popup_top()))
            .w(px(28.))
            .h(px(footer_top - m.popup_top()))
            .rounded(px(theme::RADIUS_SM))
            .cursor_pointer(),
    );
    for (w, height, ty, color) in [
        (4., h, top, theme::bg_slider_track()),
        (4., fill, top + h - fill, theme::sand()),
        (9., 9., top + h - fill - 4.5, theme::bg_volume_fill()),
    ] {
        root = root.child(
            div()
                .absolute()
                .left(px(x - w / 2.))
                .top(px(ty))
                .w(px(w))
                .h(px(height))
                .rounded_full()
                .bg(rgb(color)),
        );
    }
    root
}

fn control_meta(control: Control, playing: bool, volume: f32) -> (&'static str, &'static str) {
    match control {
        Control::Previous => ("media-prev", text::MEDIA_PREV),
        Control::Play if playing => ("media-play", text::MEDIA_PAUSE),
        Control::Play => ("media-play", text::MEDIA_PLAY),
        Control::Next => ("media-next", text::MEDIA_NEXT),
        Control::Speaker if volume > 0. => ("media-speaker", text::MEDIA_MUTE),
        Control::Speaker => ("media-speaker", text::MEDIA_UNMUTE),
    }
}
