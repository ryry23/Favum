mod state;

use super::*;
use favum_application::loading::ImageRequest;
pub(crate) use state::{ImagePane, Placement, horizontal_command, in_maximize_band};
use state::{SlotAnimation, viewing_preview};
use std::time::Duration;

impl Viewer {
    fn sync_animations(
        &mut self,
        displayed: &[ImageRequest],
        displayed_animations: Vec<(ImageRequest, Arc<image_cache::CachedAnimation>)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<(ImageRequest, Arc<RenderImage>)> {
        let now = Instant::now();
        let mut animated_images: Vec<(ImageRequest, Arc<RenderImage>)> = Vec::new();
        let earliest_next = self.image_pane.update(cx, |pane, _| {
            let mut i = 0;
            while i < pane.animations.len() {
                if !displayed.contains(&pane.animations[i].request) {
                    let mut removed = pane.animations.swap_remove(i);
                    removed.release_images(window);
                } else {
                    i += 1;
                }
            }
            for (request, animation) in displayed_animations {
                if pane.animations.iter().any(|s| s.request == request) {
                    continue;
                }
                if !animation.frames.is_empty() {
                    let delay = Duration::from_millis(animation.first_delay_ms.max(20) as u64);
                    let extra_count = animation.frames.len();
                    pane.animations.push(SlotAnimation {
                        request,
                        animation,
                        index: 0,
                        next_at: now + delay,
                        images: vec![None; extra_count],
                    });
                }
            }
            for slot in &mut pane.animations {
                if now >= slot.next_at {
                    slot.index = (slot.index + 1) % slot.frame_count();
                    let delay = Duration::from_millis(slot.delay_ms(slot.index).max(20) as u64);
                    slot.next_at = now + delay;
                    if slot.index >= 1 {
                        let image_slot = &mut slot.images[slot.index - 1];
                        if image_slot.is_none() {
                            let frame = &slot.animation.frames[slot.index - 1];
                            if let Some(buffer) = image::RgbaImage::from_raw(
                                frame.size[0] as u32,
                                frame.size[1] as u32,
                                frame.rgba.clone(),
                            ) {
                                *image_slot =
                                    Some(Arc::new(RenderImage::new(vec![image::Frame::new(
                                        buffer,
                                    )])));
                            }
                        }
                    }
                }
                if let Some(img) = slot.current_image() {
                    animated_images.push((slot.request.clone(), img));
                }
            }
            pane.animations.iter().map(|s| s.next_at).min()
        });
        if let Some(wake_at) = earliest_next {
            let need_timer = self
                .image_pane
                .read(cx)
                .anim_wake_at
                .is_none_or(|prev| prev != wake_at);
            if need_timer {
                let wait = wake_at.saturating_duration_since(now);
                let task = cx.spawn(async move |view, cx| {
                    cx.background_executor().timer(wait).await;
                    let _ = view.update(cx, |_, cx| cx.notify());
                });
                self.image_pane.update(cx, |pane, _| {
                    pane.anim_wake_at = Some(wake_at);
                    pane.anim_task = Some(task);
                });
            }
        } else {
            self.image_pane.update(cx, |pane, _| {
                pane.anim_wake_at = None;
                pane.anim_task = None;
            });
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
            .then(|| self.service.view_model().error())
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
        let animated_images = self.sync_animations(&displayed, displayed_animations, window, cx);
        let rects = layout::placed(
            width - left,
            height - top,
            &displayed_ratios,
            self.service.view_model().display_mode() == DisplayMode::ToRight,
        );
        if let Some(error) = error_text.filter(|_| displayed.is_empty()) {
            root = root.child(
                div()
                    .absolute()
                    .left(px(left))
                    .top(px(top))
                    .child(error.to_string()),
            );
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
                root = root.child(
                    div()
                        .absolute()
                        .left(px(rect[0] + left))
                        .top(px(rect[1] + top))
                        .child("画像を読み込めません"),
                );
            }
        }
        if presented_pending {
            self.pending_open = None;
        }
        root
    }
    fn attach_media(
        &mut self,
        root: Stateful<Div>,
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
        let mut root = root;
        self.image_pane
            .update(cx, |pane, _| pane.clear_animations(window));
        self.image_cache.update(cx, |cache, _| {
            cache.present(&[], &[]);
            cache.prepare(&[], &[], |image| {
                let _ = window.drop_image(image);
            });
        });
        self.service.request_images(&[], &[], Vec::new());
        let media = self.service.view_model().media().clone();
        let media_error = media.error.as_ref().map(|e| e.to_string());
        if let Some(error) = media_error.or_else(|| self.service.view_model().error()) {
            return root.child(
                div()
                    .absolute()
                    .left(px(left))
                    .top(px(top))
                    .w(px((width - left).max(0.)))
                    .h(px((height - top).max(0.)))
                    .flex()
                    .items_center()
                    .justify_center()
                    .p(px(24.))
                    .child(
                        div()
                            .max_w(px(460.))
                            .px(px(20.))
                            .py(px(16.))
                            .rounded(px(theme::RADIUS_THUMB))
                            .bg(rgb(theme::bg_home_card()))
                            .border_1()
                            .border_color(rgb(theme::border_home_card()))
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                div()
                                    .font_family(theme::FONT_ICON)
                                    .text_size(px(22.))
                                    .text_color(rgb(theme::text_muted()))
                                    .child("\u{e783}"),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(theme::text_primary()))
                                    .child("メディアを再生できません"),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(theme::text_dim()))
                                    .text_center()
                                    .child(error),
                            ),
                    ),
            );
        }
        if let Some(image) = self.media_image(window, &media, cx) {
            let ratio = if media.height > 0 {
                media.width as f32 / media.height as f32
            } else {
                1.
            };
            let rect = layout::placed(width - left, height - top, &[ratio], false)[0];
            return root.child(
                img(image)
                    .absolute()
                    .left(px(rect[0] + left))
                    .top(px(rect[1] + top))
                    .w(px(rect[2]))
                    .h(px(rect[3]))
                    .object_fit(ObjectFit::Contain),
            );
        }
        if media.ready && !media.has_video {
            root = root.child(
                div()
                    .absolute()
                    .left(px(left))
                    .top(px(top))
                    .w(px((width - left).max(0.)))
                    .h(px((height - top).max(0.)))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icons::media_icon()),
            );
        }
        root
    }
}
