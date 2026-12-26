mod media;
mod state;

use super::*;
use favum_application::loading::ImageRequest;
use state::viewing_preview;
pub(crate) use state::{ImagePane, Placement, horizontal_command, in_maximize_band};

impl Viewer {
    fn sync_animations(
        &mut self,
        displayed: &[ImageRequest],
        displayed_animations: Vec<(ImageRequest, Arc<image_cache::CachedAnimation>)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<(ImageRequest, Arc<RenderImage>)> {
        let now = Instant::now();
        let (animated_images, earliest_next) = self.image_pane.update(cx, |pane, _| {
            pane.sync_animations(displayed, displayed_animations, now, window)
        });
        if let Some(wake_at) = earliest_next {
            if self.image_pane.read(cx).needs_anim_timer(wake_at) {
                let wait = wake_at.saturating_duration_since(now);
                let task = cx.spawn(async move |view, cx| {
                    cx.background_executor().timer(wait).await;
                    let _ = view.update(cx, |_, cx| cx.notify());
                });
                self.image_pane
                    .update(cx, |pane, _| pane.set_anim_timer(wake_at, task));
            }
        } else {
            self.image_pane
                .update(cx, |pane, _| pane.clear_anim_timer());
        }
        animated_images
    }

    pub(super) fn release_view_for_list(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.service.view_model().state().viewing {
            self.image_pane.update(cx, |p, _| {
                p.clear_animations(window);
                p.clear_media_frame(window);
            });
            self.image_cache
                .update(cx, |cache, _| cache.present(&[], &[]));
        } else if !self.service.view_model().viewing_media() {
            self.image_pane
                .update(cx, |p, _| p.clear_media_frame(window));
        }
    }
    fn prepare_view_images(
        &mut self,
        window: &mut Window,
        placement: Placement,
        cx: &mut Context<Self>,
    ) -> Option<String> {
        let preview = self.seek_preview_requests(window.scale_factor(), cx);
        let frame_w = layout::view_bound(placement.width - placement.left, window.scale_factor());
        let frame_h = layout::view_bound(placement.height - placement.top, window.scale_factor());
        let state = self.service.view_model().state();
        let count = self.service.view_model().view_count();
        let request_at = |index: usize| {
            self.service.view_model().document_path().map_or_else(
                || {
                    self.service
                        .view_model()
                        .current_contents()
                        .and_then(|contents| {
                            contents.images.get(index).map(|image| {
                                self.service.request(image.path.clone(), frame_w, frame_h)
                            })
                        })
                },
                |path| {
                    (index < count).then(|| {
                        self.service
                            .request_frame(path.clone(), index as u32, frame_w, frame_h)
                    })
                },
            )
        };
        let indices: Vec<_> = if state.viewing {
            state
                .current_unit(self.service.view_model().display_mode(), count)
                .map(|unit| unit.images.collect())
                .unwrap_or_default()
        } else {
            vec![]
        };
        let cache = self.image_cache.read(cx);
        let current: Vec<_> = indices
            .iter()
            .filter_map(|index| request_at(*index).map(|request| cache.resolve(&request)))
            .collect();
        let mut groups: Vec<Vec<_>> = if state.viewing {
            state
                .neighbors(
                    self.service.view_model().display_mode(),
                    count,
                    self.image_pane.read(cx).direction,
                    5,
                )
                .into_iter()
                .map(|range| {
                    range
                        .filter_map(|index| {
                            request_at(index).map(|request| cache.resolve(&request))
                        })
                        .collect()
                })
                .collect()
        } else {
            Vec::new()
        };
        if viewing_preview(state.viewing, &preview) {
            groups.insert(
                0,
                preview
                    .iter()
                    .map(|request| cache.resolve(request))
                    .collect(),
            );
        }
        let ratios: Vec<_> = indices
            .iter()
            .zip(&current)
            .map(|(i, r)| {
                state
                    .metadata
                    .get(*i)
                    .filter(|m| m.width > 0 && m.height > 0)
                    .map(|m| m.width as f32 / m.height as f32)
                    .or_else(|| cache.ratio(r))
                    .unwrap_or(1.)
            })
            .collect();
        let viewing = state.viewing;
        let error_text = (viewing && indices.is_empty())
            .then(|| {
                self.service
                    .view_model()
                    .error_ref()
                    .map(text::error_message)
            })
            .flatten();
        if viewing {
            let is_picking = self.service.view_model().is_picking();
            let mut drop_count = 0usize;
            let mut drop_ms = 0.0f64;
            let track_drop = perf::enabled();
            let (retained, missing) = self.image_cache.update(cx, |cache, _| {
                cache.present(&current, &ratios);
                cache.prepare_view(&current, &groups, is_picking, |image| {
                    let start = track_drop.then(Instant::now);
                    let _ = window.drop_image(image);
                    if let Some(start) = start {
                        drop_count += 1;
                        drop_ms += perf::ms(start.elapsed());
                    }
                })
            });
            if track_drop && drop_count > 0 && (drop_ms >= 1.0 || drop_count >= 10) {
                perf::write_fields(|| {
                    format!(
                        r#""kind":"image_drop","scope":"view","count":{drop_count},"drop_ms":{drop_ms:.3}"#
                    )
                });
            }
            self.service.request_images(&retained, &current, missing);
        }
        error_text
    }

    pub(super) fn attach_images(
        &mut self,
        mut root: Stateful<Div>,
        window: &mut Window,
        placement: Placement,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let Placement {
            left,
            top,
            width,
            height,
        } = placement;
        if self.service.view_model().viewing_media() {
            return self.attach_media(root, window, placement, cx);
        }
        let error_text = self.prepare_view_images(window, placement, cx);
        let (displayed, displayed_ratios, displayed_animations) = {
            let cache = self.image_cache.read(cx);
            let pane = self.image_pane.read(cx);
            let (displayed, displayed_ratios) = cache.displayed();
            let displayed_animations: Vec<_> = displayed
                .iter()
                .filter(|req| !pane.animations.iter().any(|s| &s.request == *req))
                .filter_map(|req| cache.animation(req).map(|frames| (req.clone(), frames)))
                .collect();
            (
                displayed.to_vec(),
                displayed_ratios.to_vec(),
                displayed_animations,
            )
        };
        let animated_images =
            if displayed_animations.is_empty() && self.image_pane.read(cx).animations.is_empty() {
                Vec::new()
            } else {
                self.sync_animations(&displayed, displayed_animations, window, cx)
            };
        let rects = layout::placed(
            width - left,
            height - top,
            &displayed_ratios,
            self.service.view_model().display_mode() == DisplayMode::ToRight,
        );
        if let Some(error) = error_text.filter(|_| displayed.is_empty()) {
            root = root.child(ui::error_card_overlay(
                left,
                top,
                width - left,
                height - top,
                error,
                None,
            ));
        }
        let cache = self.image_cache.read(cx);
        let mut presented_pending = false;
        for (request, rect) in displayed.iter().zip(rects) {
            let animated = animated_images
                .iter()
                .find(|(req, _)| req == request)
                .map(|(_, img)| img.clone());
            if let Some(image) = animated.or_else(|| cache.get(request)) {
                if let Some((pending_path, opened_at)) = self.pending_open.as_ref()
                    && &request.path == pending_path
                {
                    let elapsed_ms = perf::ms(opened_at.elapsed());
                    let escaped = perf::json_escape(&request.path.to_string_lossy());
                    let (rw, rh) = (request.width, request.height);
                    perf::write_fields(|| {
                        format!(
                            r#""kind":"image_presented","open_to_present_ms":{elapsed_ms:.3},"w":{rw},"h":{rh},"path":"{escaped}""#
                        )
                    });
                    presented_pending = true;
                }
                root = root.child(
                    img(image)
                        .absolute()
                        .left(px(rect[0] + left))
                        .top(px(rect[1] + top))
                        .w(px(rect[2]))
                        .h(px(rect[3]))
                        .object_fit(ObjectFit::Contain),
                );
            } else if cache.failed(request) {
                root = root.child(ui::error_card_overlay(
                    rect[0] + left,
                    rect[1] + top,
                    rect[2],
                    rect[3],
                    text::IMAGE_LOAD_FAILED,
                    None,
                ));
            }
        }
        if presented_pending {
            self.pending_open = None;
        }
        root
    }
}
