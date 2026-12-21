// 画像・動画のシークバーとフッター操作（ホバー・ドラッグ・プレビュー・音量）が SeekBar の状態を共有するため1ファイルにまとめている。
use super::layout::{FooterRect, TrackRect};
use super::*;
use pixhive_application::loading::ImageRequest;
use pixhive_domain::viewing::DisplayUnit;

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
        footer: FooterRect,
        height: f32,
        cx: &mut Context<Self>,
    ) {
        if !self.footer_available() || self.menu.is_some() {
            let s = self.seek.read(cx);
            if s.hover || s.drag || s.revealed {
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
        let preview_index = if !viewing_media {
            self.seek_index_at(track, x)
        } else {
            None
        };
        let notify = self.seek.update(cx, |s, _| {
            let revealed = footer.floating
                && footer.revealed(x, y, height, s.revealed || s.drag || volume_visible);
            let hover = (!viewing_media || media_seek)
                && (!footer.floating || revealed)
                && layout::in_seek_hit(x, y, footer, track);
            let changed = hover != s.hover || revealed != s.revealed;
            s.x = x;
            s.y = y;
            s.hover = hover;
            s.revealed = revealed;
            if changed || hover || s.drag {
                s.preview = if (hover || s.drag) && !viewing_media {
                    preview_index
                } else {
                    None
                };
                true
            } else {
                false
            }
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
            self.seek.update(cx, |s, _| {
                s.x = x;
                s.y = y;
                s.drag = true;
                s.hover = true;
                if !viewing_media {
                    s.preview = preview_index;
                }
            });
            cx.notify();
        }
        true
    }
    pub(super) fn finish_seek(&mut self, footer: FooterRect, cx: &mut Context<Self>) {
        if !self.seek.read(cx).drag {
            return;
        }
        let track = self.seek_track(footer);
        let x = self.seek.update(cx, |s, _| {
            s.drag = false;
            s.preview = None;
            s.hover = layout::in_seek_hit(s.x, s.y, footer, track);
            s.x
        });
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
        if !self.seek.read(cx).drag {
            return false;
        }
        self.seek.update(cx, |s, _| {
            s.drag = false;
            s.preview = None;
            s.hover = false;
        });
        cx.notify();
        true
    }
    pub(super) fn seek_preview_requests(&self, scale: f32, cx: &App) -> Vec<ImageRequest> {
        if self.service.view_model().viewing_media() {
            return vec![];
        }
        let s = self.seek.read(cx);
        let Some(index) = s.preview.filter(|_| s.hover || s.drag) else {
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
            (m.position / m.duration).clamp(0., 1.) as f32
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
                .rounded(px(8.))
                .bg(rgba(theme::BG_FOOTER_FLOATING))
                .border_1()
                .border_color(rgb(theme::BORDER_FOOTER_FLOATING))
        } else {
            panel
                .bg(rgb(theme::BG_FOOTER))
                .border_t_1()
                .border_color(rgb(theme::BORDER_SUBTLE))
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
        root = root.child(line(track.left, track.width, 0x3d3d3d));
        let fill_w = track.width * fill;
        if enabled && fill_w > 0. {
            let start = if reverse {
                track.left + track.width - fill_w
            } else {
                track.left
            };
            root = root.child(line(start, fill_w, 0xc9b8a8));
        }
        let (thumb, color) = if active {
            (layout::SEEK_THUMB_ACTIVE, 0xf5f5f5)
        } else {
            (layout::SEEK_THUMB, 0xe5dcd2)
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
            root = self.attach_seek_preview(root, index, track, footer.top, scale, cx);
        }
        root
    }
    fn attach_seek_preview(
        &mut self,
        mut root: Stateful<Div>,
        index: usize,
        track: TrackRect,
        footer_top: f32,
        scale: f32,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let count = self.seek_count();
        let Some(unit) = self.service.state().preview_unit(
            self.service.view_model().display_mode(),
            count,
            index,
        ) else {
            return root;
        };
        let ratios: Vec<f32> = unit
            .images
            .clone()
            .map(|i| {
                self.service
                    .state()
                    .metadata
                    .get(i)
                    .filter(|m| m.width > 0 && m.height > 0)
                    .map(|m| m.width as f32 / m.height as f32)
                    .unwrap_or(0.7)
            })
            .collect();
        if ratios.is_empty() {
            return root;
        }
        if track.width <= 4. || footer_top <= 12. {
            return root;
        }
        let mut preview_h = layout::SEEK_PREVIEW.min(footer_top - 12.);
        let mut widths: Vec<f32> = ratios.iter().map(|ratio| ratio * preview_h).collect();
        let mut total: f32 = widths.iter().sum();
        let max_w = track.width - 4.;
        if total > max_w {
            let scale = max_w / total;
            preview_h *= scale;
            widths = ratios.iter().map(|ratio| ratio * preview_h).collect();
            total = widths.iter().sum();
        }
        let origin = layout::preview_left(
            self.seek.read(cx).x,
            total,
            track.left + 2.,
            track.width - 4.,
        );
        let top = footer_top - 10. - preview_h;
        let edge = layout::thumbnail_request(layout::SEEK_PREVIEW, scale);
        let requests = self.requests_for_unit(&unit, edge, edge);
        let order: Vec<usize> = if self.service.view_model().display_mode() == DisplayMode::ToRight
        {
            (0..widths.len()).collect()
        } else {
            (0..widths.len()).rev().collect()
        };
        let mut x = origin;
        root = root.child(
            div()
                .absolute()
                .left(px(origin - 2.))
                .top(px(top - 2.))
                .w(px(total + 4.))
                .h(px(preview_h + 4.))
                .bg(rgb(theme::BG_SEEK_RAIL)),
        );
        for i in order {
            let w = widths[i];
            root = root.child(
                div()
                    .absolute()
                    .left(px(x))
                    .top(px(top))
                    .w(px(w))
                    .h(px(preview_h))
                    .bg(rgb(theme::BG_SEEK_PREVIEW)),
            );
            if let Some(request) = requests.get(i) {
                let cache = self.image_cache.read(cx);
                let resolved = cache.resolve(request);
                if let Some(image) = cache.get(&resolved) {
                    root = root.child(
                        img(image)
                            .absolute()
                            .left(px(x))
                            .top(px(top))
                            .w(px(w))
                            .h(px(preview_h))
                            .object_fit(ObjectFit::Contain),
                    );
                }
            }
            x += w;
        }
        root
    }
}
