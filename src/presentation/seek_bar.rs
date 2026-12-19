use super::*;
use crate::{application::loading::ImageRequest, domain::viewing::DisplayUnit};

#[derive(Default)]
pub(super) struct SeekBar {
    pub hover: bool,
    pub drag: bool,
    pub preview: Option<usize>,
    pub x: f32,
    pub y: f32,
}

impl Viewer {
    pub(super) fn clear_seek(&mut self) {
        self.seek = SeekBar::default();
    }
    fn seek_to_left(&self) -> bool {
        self.service.display_mode() == DisplayMode::ToLeft
    }
    fn seek_count(&self) -> usize {
        self.service.view_count()
    }
    fn media_seek(&self) -> bool {
        self.service.viewing_media() && self.service.media().duration > 0.
    }
    fn media_ratio_at(&self, x: f32, left: f32, pane_width: f32) -> f64 {
        f64::from(layout::seek_t(x, left, pane_width).clamp(0., 1.))
    }
    pub(super) fn seek_visible(&self, fullscreen: bool, height: f32) -> bool {
        if !self.service.state().viewing || self.menu.is_some() {
            return false;
        }
        if self.service.viewing_media() {
            if !self.media_seek() {
                return false;
            }
        } else if self.seek_count() == 0 {
            return false;
        }
        !fullscreen
            || self.seek.drag
            || self.seek.hover
            || layout::in_seek_band(self.seek.y, height, layout::SEEK_REVEAL)
    }
    pub(super) fn seek_hit(
        &self,
        position: Point<Pixels>,
        left: f32,
        width: f32,
        height: f32,
        fullscreen: bool,
    ) -> bool {
        let x = f32::from(position.x);
        let y = f32::from(position.y);
        self.seek_visible(fullscreen, height)
            && x >= left
            && x < width
            && layout::in_seek_band(y, height, layout::SEEK_HIT)
    }
    fn seek_index_at(&self, x: f32, left: f32, pane_width: f32) -> Option<usize> {
        let count = self.seek_count();
        let t = layout::seek_t(x, left, pane_width);
        let ratio = layout::seek_ratio(t, self.seek_to_left());
        layout::seek_index(ratio, count)
    }
    pub(super) fn track_seek_pointer(
        &mut self,
        position: Point<Pixels>,
        left: f32,
        width: f32,
        height: f32,
        fullscreen: bool,
        cx: &mut Context<Self>,
    ) {
        if !self.service.state().viewing {
            if self.seek.hover || self.seek.drag || self.seek.preview.is_some() {
                self.clear_seek();
                cx.notify();
            }
            return;
        }
        let x = f32::from(position.x);
        let y = f32::from(position.y);
        self.seek.x = x;
        self.seek.y = y;
        let over = self.seek_hit(position, left, width, height, fullscreen)
            || (self.seek.drag && x >= left && x < width);
        if self.seek.drag || over {
            self.seek.hover = over || self.seek.drag;
            self.seek.preview = if self.service.viewing_media() {
                None
            } else {
                self.seek_index_at(x.clamp(left, width), left, width - left)
            };
            cx.notify();
        } else if self.seek.hover || self.seek.preview.is_some() {
            self.seek.hover = false;
            if !self.seek.drag {
                self.seek.preview = None;
            }
            cx.notify();
        } else if fullscreen {
            let reveal = layout::in_seek_band(y, height, layout::SEEK_REVEAL);
            if reveal {
                cx.notify();
            }
        }
    }
    pub(super) fn begin_seek(
        &mut self,
        position: Point<Pixels>,
        left: f32,
        width: f32,
        height: f32,
        fullscreen: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        self.seek.x = f32::from(position.x);
        self.seek.y = f32::from(position.y);
        if self.menu.is_some()
            || self.service.is_picking()
            || !self.seek_hit(position, left, width, height, fullscreen)
        {
            return false;
        }
        self.seek.drag = true;
        self.seek.hover = true;
        self.seek.preview = if self.service.viewing_media() {
            None
        } else {
            self.seek_index_at(self.seek.x, left, width - left)
        };
        self.image_clicks = Default::default();
        cx.notify();
        true
    }
    pub(super) fn finish_seek(&mut self, left: f32, width: f32, cx: &mut Context<Self>) {
        if !self.seek.drag {
            return;
        }
        let media = self.service.viewing_media();
        let ratio =
            media.then(|| self.media_ratio_at(self.seek.x.clamp(left, width), left, width - left));
        let index = (!media)
            .then(|| self.seek_index_at(self.seek.x.clamp(left, width), left, width - left))
            .flatten();
        self.seek.drag = false;
        self.seek.preview = None;
        self.seek.hover = false;
        if let Some(ratio) = ratio {
            self.command(ViewerCommand::SeekMedia(ratio), cx);
        } else if let Some(index) = index
            && self
                .service
                .state()
                .seek_enabled(self.service.display_mode(), self.seek_count())
        {
            self.command(ViewerCommand::Seek(index), cx);
        } else {
            cx.notify();
        }
    }
    pub(super) fn cancel_seek(&mut self, cx: &mut Context<Self>) -> bool {
        if !self.seek.drag {
            return false;
        }
        self.seek.drag = false;
        self.seek.preview = None;
        self.seek.hover = false;
        cx.notify();
        true
    }
    pub(super) fn seek_preview_requests(&self, scale: f32) -> Vec<ImageRequest> {
        if self.service.viewing_media() {
            return vec![];
        }
        let Some(index) = self
            .seek
            .preview
            .filter(|_| self.seek.hover || self.seek.drag)
        else {
            return vec![];
        };
        let count = self.seek_count();
        let Some(unit) =
            self.service
                .state()
                .preview_unit(self.service.display_mode(), count, index)
        else {
            return vec![];
        };
        let edge = layout::thumbnail_request(layout::SEEK_PREVIEW, scale);
        self.requests_for_unit(&unit, edge, edge)
    }
    fn requests_for_unit(&self, unit: &DisplayUnit, width: u32, height: u32) -> Vec<ImageRequest> {
        unit.images
            .clone()
            .filter_map(|index| {
                self.service.document_path().map_or_else(
                    || {
                        self.service.current_contents().and_then(|contents| {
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
        left: f32,
        width: f32,
        height: f32,
        fullscreen: bool,
        scale: f32,
    ) -> Stateful<Div> {
        if !self.seek_visible(fullscreen, height) {
            return root;
        }
        let pane_width = (width - left).max(0.);
        let count = self.seek_count();
        let mode = self.service.display_mode();
        let media = self.service.viewing_media();
        let enabled = if media {
            self.media_seek()
        } else {
            self.service.state().seek_enabled(mode, count)
        };
        let active = self.seek.hover || self.seek.drag;
        let bar_h = if active {
            layout::SEEK_BAR_ACTIVE
        } else {
            layout::SEEK_BAR
        };
        let fill = if media {
            let duration = self.service.media().duration.max(f64::EPSILON);
            let position = if self.seek.drag {
                self.media_ratio_at(self.seek.x.clamp(left, width), left, pane_width) * duration
            } else {
                self.service.media().position
            };
            (position / duration).clamp(0., 1.) as f32
        } else {
            let (progress, last) = self
                .service
                .state()
                .seek_progress(mode, count)
                .unwrap_or((0, false));
            if enabled {
                layout::seek_progress(progress, count, last)
            } else {
                0.5
            }
        };
        let thumb_t = if media {
            fill
        } else {
            layout::seek_ratio(fill, self.seek_to_left())
        };
        let track_top = height - bar_h;
        root = root.child(
            div()
                .absolute()
                .left(px(left))
                .top(px(height - layout::SEEK_HIT))
                .w(px(pane_width))
                .h(px(layout::SEEK_HIT)),
        );
        let fill_w = pane_width * fill;
        let reverse = !media && self.seek_to_left();
        let (fill_left, rest_left, rest_w) = if reverse {
            (left + pane_width - fill_w, left, pane_width - fill_w)
        } else {
            (left, left + fill_w, pane_width - fill_w)
        };
        root = root.child(
            div()
                .absolute()
                .left(px(rest_left))
                .top(px(track_top))
                .w(px(rest_w.max(0.)))
                .h(px(bar_h))
                .bg(rgb(0x3a3a3a)),
        );
        root = root.child(
            div()
                .absolute()
                .left(px(fill_left))
                .top(px(track_top))
                .w(px(fill_w.max(0.)))
                .h(px(bar_h))
                .bg(rgb(0xbdbdbd)),
        );
        if active && enabled {
            let thumb = layout::SEEK_THUMB;
            let thumb_x = (left + thumb_t * pane_width - thumb / 2.)
                .clamp(left, (left + pane_width - thumb).max(left));
            root = root.child(
                div()
                    .absolute()
                    .left(px(thumb_x))
                    .top(px(height - thumb))
                    .w(px(thumb))
                    .h(px(thumb))
                    .rounded_full()
                    .bg(rgb(0xf0f0f0)),
            );
        }
        if active
            && !media
            && let Some(index) = self.seek.preview
        {
            root = self.attach_seek_preview(root, index, left, pane_width, height, scale);
        }
        root
    }
    fn attach_seek_preview(
        &mut self,
        mut root: Stateful<Div>,
        index: usize,
        left: f32,
        pane_width: f32,
        height: f32,
        scale: f32,
    ) -> Stateful<Div> {
        let count = self.seek_count();
        let Some(unit) =
            self.service
                .state()
                .preview_unit(self.service.display_mode(), count, index)
        else {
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
        let mut preview_h = layout::SEEK_PREVIEW;
        let mut widths: Vec<f32> = ratios.iter().map(|ratio| ratio * preview_h).collect();
        let mut total: f32 = widths.iter().sum();
        let max_w = (pane_width - 16.).max(1.);
        if total > max_w {
            let scale = max_w / total;
            preview_h *= scale;
            widths = ratios.iter().map(|ratio| ratio * preview_h).collect();
            total = widths.iter().sum();
        }
        let origin = layout::preview_left(self.seek.x, total, left, pane_width);
        let top = (height - layout::SEEK_HIT - 8. - preview_h).max(0.);
        let edge = layout::thumbnail_request(layout::SEEK_PREVIEW, scale);
        let requests = self.requests_for_unit(&unit, edge, edge);
        let order: Vec<usize> = if self.service.display_mode() == DisplayMode::ToRight {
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
                .bg(rgb(0x111111)),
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
                    .bg(rgb(0x1c1c1c)),
            );
            if let Some(request) = requests.get(i) {
                let resolved = self.image_cache.resolve(request);
                if let Some(image) = self.image_cache.get(&resolved) {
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
