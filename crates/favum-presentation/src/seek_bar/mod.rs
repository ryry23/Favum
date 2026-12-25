mod preview;

use super::layout::{FooterRect, TrackRect};
use super::*;
use favum_application::loading::ImageRequest;
use favum_domain::viewing::DisplayUnit;

pub(super) struct SeekPointerUpdate {
    x: f32,
    y: f32,
    left_pressed: bool,
    footer: FooterRect,
    height: f32,
    track: TrackRect,
    volume_visible: bool,
    viewing_media: bool,
    media_seek: bool,
    preview_index: Option<usize>,
}

#[derive(Default)]
pub(super) struct SeekBar {
    revealed: bool,
    hover: bool,
    drag: bool,
    preview: Option<usize>,
    x: f32,
    y: f32,
}

impl SeekBar {
    pub(super) fn reset(&mut self) {
        *self = Self::default();
    }
    pub(super) fn is_revealed(&self) -> bool {
        self.revealed
    }
    pub(super) fn is_dragging(&self) -> bool {
        self.drag
    }
    pub(super) fn set_revealed(&mut self, revealed: bool) {
        self.revealed = revealed;
    }
    pub(super) fn set_pointer(&mut self, x: f32, y: f32) {
        self.x = x;
        self.y = y;
    }
    pub(super) fn pointer_x(&self) -> f32 {
        self.x
    }
    pub(super) fn has_active_state(&self) -> bool {
        self.hover || self.drag || self.revealed
    }
    pub(super) fn preview_when_active(&self) -> Option<usize> {
        self.preview.filter(|_| self.hover || self.drag)
    }
    pub(super) fn track_pointer(&mut self, next: SeekPointerUpdate) -> bool {
        let drag_canceled = self.drag && !next.left_pressed;
        if drag_canceled {
            self.drag = false;
            self.preview = None;
        }
        let revealed = next.footer.floating
            && next.footer.revealed(
                next.x,
                next.y,
                next.height,
                self.revealed || self.drag || next.volume_visible,
            );
        let hover = (!next.viewing_media || next.media_seek)
            && (!next.footer.floating || revealed)
            && layout::in_seek_hit(next.x, next.y, next.footer, next.track);
        let changed = drag_canceled || hover != self.hover || revealed != self.revealed;
        self.x = next.x;
        self.y = next.y;
        self.hover = hover;
        self.revealed = revealed;
        if changed || hover || self.drag {
            self.preview = if (hover || self.drag) && !next.viewing_media {
                next.preview_index
            } else {
                None
            };
            true
        } else {
            false
        }
    }
    pub(super) fn begin_drag(
        &mut self,
        x: f32,
        y: f32,
        viewing_media: bool,
        preview_index: Option<usize>,
    ) {
        self.x = x;
        self.y = y;
        self.drag = true;
        self.hover = true;
        if !viewing_media {
            self.preview = preview_index;
        }
    }
    pub(super) fn finish_drag(&mut self, footer: FooterRect, track: TrackRect) -> f32 {
        self.drag = false;
        self.preview = None;
        self.hover = layout::in_seek_hit(self.x, self.y, footer, track);
        self.x
    }
    pub(super) fn cancel_drag(&mut self) {
        self.drag = false;
        self.preview = None;
        self.hover = false;
    }
}

impl EventEmitter<ViewerCommand> for SeekBar {}

impl Viewer {
    pub(super) fn clear_seek(&mut self, cx: &mut Context<Self>) {
        self.seek.update(cx, |s, _| s.reset());
    }
    fn seek_to_left(&self) -> bool {
        self.service.view_model().display_mode() == DisplayMode::ToLeft
    }
    fn seek_count(&self) -> usize {
        self.service.view_model().view_count()
    }
    fn seek_track(&self, footer: FooterRect) -> TrackRect {
        if self.service.view_model().viewing_media() {
            self.controls(footer).track
        } else {
            layout::track_rect(footer, 0., 0.)
        }
    }
    fn media_seek(&self) -> bool {
        self.service.view_model().viewing_media()
            && self.service.view_model().media().duration.is_finite()
            && self.service.view_model().media().duration > 0.
    }
    pub(super) fn footer_available(&self) -> bool {
        self.service.view_model().state().viewing
            && (self.service.view_model().viewing_media() || self.seek_count() > 0)
    }
    fn seek_enabled(&self) -> bool {
        if self.service.view_model().viewing_media() {
            self.media_seek()
        } else {
            self.service
                .state()
                .seek_enabled(self.service.view_model().display_mode(), self.seek_count())
        }
    }
    fn seek_index_at(&self, track: TrackRect, x: f32) -> Option<usize> {
        layout::seek_index(
            layout::seek_ratio(track.ratio(x), self.seek_to_left()),
            self.seek_count(),
        )
    }
    pub(super) fn track_seek_pointer(
        &mut self,
        position: Point<Pixels>,
        left_pressed: bool,
        footer: FooterRect,
        height: f32,
        cx: &mut Context<Self>,
    ) {
        if !self.footer_available() || self.menu.is_some() {
            if self.seek.read(cx).has_active_state() {
                self.clear_seek(cx);
                cx.notify();
            }
            return;
        }
        let x = f32::from(position.x);
        let y = f32::from(position.y);
        let track = self.seek_track(footer);
        let volume_visible = self.volume_visible(cx);
        let viewing_media = self.service.view_model().viewing_media();
        let media_seek = self.media_seek();
        let preview_index = (!viewing_media)
            .then(|| self.seek_index_at(track, x))
            .flatten();
        let notify = self.seek.update(cx, |s, _| {
            s.track_pointer(SeekPointerUpdate {
                x,
                y,
                left_pressed,
                footer,
                height,
                track,
                volume_visible,
                viewing_media,
                media_seek,
                preview_index,
            })
        });
        if notify {
            cx.notify();
        }
    }
    pub(super) fn begin_seek(
        &mut self,
        position: Point<Pixels>,
        footer: FooterRect,
        cx: &mut Context<Self>,
    ) -> bool {
        let x = f32::from(position.x);
        let y = f32::from(position.y);
        if !footer.contains(x, y) {
            return false;
        }
        self.image_pane.update(cx, |p, _| p.reset_media_click());
        let track = self.seek_track(footer);
        if !self.service.view_model().is_picking()
            && self.seek_enabled()
            && layout::in_seek_hit(x, y, footer, track)
        {
            let viewing_media = self.service.view_model().viewing_media();
            let preview_index = (!viewing_media)
                .then(|| self.seek_index_at(track, x))
                .flatten();
            self.seek
                .update(cx, |s, _| s.begin_drag(x, y, viewing_media, preview_index));
            cx.notify();
        }
        true
    }
    pub(super) fn finish_seek(&mut self, footer: FooterRect, cx: &mut Context<Self>) {
        if !self.seek.read(cx).is_dragging() {
            return;
        }
        let track = self.seek_track(footer);
        let x = self.seek.update(cx, |s, _| s.finish_drag(footer, track));
        if !self.footer_available()
            || self.menu.is_some()
            || !self.seek_enabled()
            || track.width <= 0.
        {
            cx.notify();
            return;
        }
        if self.service.view_model().viewing_media() {
            self.command(ViewerCommand::SeekMedia(f64::from(track.ratio(x))), cx);
        } else if let Some(index) = self.seek_index_at(track, x) {
            self.command(ViewerCommand::Seek(index), cx);
        }
    }
    pub(super) fn cancel_seek(&mut self, cx: &mut Context<Self>) -> bool {
        if !self.seek.read(cx).is_dragging() {
            return false;
        }
        self.seek.update(cx, |s, _| s.cancel_drag());
        cx.notify();
        true
    }
    pub(super) fn seek_preview_requests(&self, scale: f32, cx: &App) -> Vec<ImageRequest> {
        if self.service.view_model().viewing_media() {
            return vec![];
        }
        let Some(index) = self.seek.read(cx).preview_when_active() else {
            return vec![];
        };
        let count = self.seek_count();
        let Some(unit) = self.service.state().preview_unit(
            self.service.view_model().display_mode(),
            count,
            index,
        ) else {
            return vec![];
        };
        let edge = layout::thumbnail_request(layout::SEEK_PREVIEW, scale);
        self.requests_for_unit(&unit, edge, edge)
    }
    fn requests_for_unit(&self, unit: &DisplayUnit, width: u32, height: u32) -> Vec<ImageRequest> {
        unit.images
            .clone()
            .filter_map(|index| {
                self.service.view_model().document_path().map_or_else(
                    || {
                        self.service
                            .view_model()
                            .current_contents()
                            .and_then(|contents| {
                                contents.images.get(index).map(|image| {
                                    self.service.request(image.path.clone(), width, height)
                                })
                            })
                    },
                    |path| {
                        (index < self.seek_count()).then(|| {
                            self.service
                                .request_frame(path.clone(), index as u32, width, height)
                        })
                    },
                )
            })
            .collect()
    }
    pub(super) fn attach_seek_bar(
        &mut self,
        mut root: Stateful<Div>,
        footer: FooterRect,
        scale: f32,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let track = self.seek_track(footer);
        let count = self.seek_count();
        let mode = self.service.view_model().display_mode();
        let media = self.service.view_model().viewing_media();
        let enabled = self.seek_enabled();
        let s = self.seek.read(cx);
        let seek_hover = s.hover;
        let seek_drag = s.drag;
        let seek_x = s.x;
        let seek_preview = s.preview;
        let active = enabled && (seek_hover || seek_drag);
        let bar_h = if active {
            layout::SEEK_BAR_ACTIVE
        } else {
            layout::SEEK_BAR
        };
        let reverse = !media && self.seek_to_left();
        let fill = if !enabled {
            0.5
        } else if seek_drag {
            layout::seek_ratio(track.ratio(seek_x), reverse)
        } else if media {
            let m = self.service.view_model().media();
            if m.position.is_finite() && m.duration.is_finite() && m.duration > 0. {
                (m.position / m.duration).clamp(0., 1.) as f32
            } else {
                0.
            }
        } else {
            let (progress, last) = self
                .service
                .state()
                .seek_progress(mode, count)
                .unwrap_or((0, false));
            layout::seek_progress(progress, count, last)
        };
        let panel = div()
            .absolute()
            .left(px(footer.left))
            .top(px(footer.top))
            .w(px(footer.width))
            .h(px(footer.height));
        root = root.child(if footer.floating {
            panel
                .rounded(px(theme::RADIUS_UI))
                .bg(rgba(theme::bg_footer_floating()))
                .border_1()
                .border_color(rgb(theme::border_popup()))
        } else {
            panel
                .bg(rgb(theme::bg_base()))
                .border_t_1()
                .border_color(rgb(theme::border_subtle()))
        });
        if track.width <= 0. || (media && !enabled) {
            return root;
        }
        let line = |x: f32, w: f32, color: u32| {
            div()
                .absolute()
                .left(px(x))
                .top(px(track.center - bar_h / 2.))
                .w(px(w))
                .h(px(bar_h))
                .rounded(px(bar_h / 2.))
                .bg(rgb(color))
        };
        root = root.child(line(track.left, track.width, theme::bg_slider_track()));
        let fill_w = track.width * fill;
        if enabled && fill_w > 0. {
            let start = if reverse {
                track.left + track.width - fill_w
            } else {
                track.left
            };
            root = root.child(line(start, fill_w, theme::sand()));
        }
        let (thumb, color) = if active {
            (layout::SEEK_THUMB_ACTIVE, theme::bg_slider_thumb_active())
        } else {
            (layout::SEEK_THUMB, theme::bg_volume_fill())
        };
        let thumb = thumb.min(track.width);
        let offset = (layout::seek_ratio(fill, reverse) * track.width - thumb / 2.)
            .clamp(0., track.width - thumb);
        root = root.child(
            div()
                .absolute()
                .left(px(track.left + offset))
                .top(px(track.center - thumb / 2.))
                .w(px(thumb))
                .h(px(thumb))
                .rounded_full()
                .bg(rgb(color)),
        );
        if media && active {
            root = self.attach_time_preview(root, footer, cx);
        }
        if !media && let Some(index) = seek_preview {
            root = self.attach_unit_preview(root, index, track, footer.top, scale, cx);
        }
        root
    }

    fn attach_unit_preview(
        &self,
        root: Stateful<Div>,
        index: usize,
        track: TrackRect,
        footer_top: f32,
        scale: f32,
        cx: &App,
    ) -> Stateful<Div> {
        let count = self.seek_count();
        let requests = self.seek_preview_requests(scale, cx);
        let ctx = preview::SeekPreviewContext {
            pointer_x: self.seek.read(cx).x,
            count,
            index,
            track,
            footer_top,
            requests: &requests,
        };
        preview::attach_seek_preview(root, &self.service, self.image_cache.read(cx), ctx)
    }
}
