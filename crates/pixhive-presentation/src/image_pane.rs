// 画像・動画表示ペイン（アニメーション更新・配置・クリック操作・描画）が ImagePane の状態を共有するため1ファイルにまとめている。
use super::*;
use pixhive_application::loading::{AnimationFrame, ImageRequest};
use std::time::Duration;

struct SlotAnimation {
    request: ImageRequest,
    frames: Arc<Vec<AnimationFrame>>,
    index: usize,
    next_at: Instant,
    current_image: Option<Arc<RenderImage>>,
}

pub(super) struct ImagePane {
    clicks: window::ImageClicks,
    direction: Direction,
    wheel_step: Option<Instant>,
    wheel_input: Option<Instant>,
    wheel_sum: f32,
    media_frame: Option<MediaFrame>,
    media_click: bool,
    animations: Vec<SlotAnimation>,
    anim_task: Option<Task<()>>,
    anim_wake_at: Option<Instant>,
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
            media_click: false,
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
        for slot in self.animations.drain(..) {
            if let Some(image) = slot.current_image {
                let _ = window.drop_image(image);
            }
        }
    }

    pub fn stop_animations_without_window(&mut self) {
        self.anim_task = None;
        self.anim_wake_at = None;
        self.animations.clear();
    }

    pub(super) fn reset_clicks(&mut self) {
        self.clicks = Default::default();
    }

    pub(super) fn reset_media_click(&mut self) {
        self.clicks = Default::default();
        self.media_click = false;
    }

    pub(super) fn set_direction(&mut self, direction: Direction) {
        self.direction = direction;
    }

    pub(super) fn set_media_click(&mut self, active: bool) {
        self.media_click = active;
    }

    pub(super) fn take_media_click(&mut self) -> bool {
        std::mem::replace(&mut self.media_click, false)
    }

    pub(super) fn should_toggle_maximize(&mut self, in_band: bool, click_count: usize) -> bool {
        self.clicks.should_toggle(in_band, click_count)
    }

    pub(super) fn step_wheel(&mut self, now: Instant, y: f32, precise: bool) -> bool {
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
            .is_some_and(|t| now.duration_since(t).as_millis() < 180)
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

    pub(super) fn cached_media_frame(
        &self,
        generation: u64,
        frame_id: u64,
    ) -> Option<Arc<RenderImage>> {
        self.media_frame
            .as_ref()
            .filter(|(id, _)| *id == (generation, frame_id))
            .map(|(_, image)| image.clone())
    }

    pub(super) fn replace_media_frame(
        &mut self,
        key: (u64, u64),
        image: Arc<RenderImage>,
    ) -> Option<Arc<RenderImage>> {
        self.media_frame.replace((key, image)).map(|(_, old)| old)
    }
}

impl EventEmitter<ViewerCommand> for ImagePane {}

#[derive(Clone, Copy)]
pub(super) struct Placement {
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
}

impl Viewer {
    pub(super) fn release_view_for_list(&mut self, cx: &mut Context<Self>) {
        if !self.service.view_model().state().viewing {
            self.image_pane
                .update(cx, |p, _| p.stop_animations_without_window());
            self.image_cache
                .update(cx, |cache, _| cache.present(&[], &[]));
        }
    }
    #[expect(
        clippy::too_many_lines,
        reason = "閲覧面の画像配置・見開き合成・オーバーレイ組み立てを一括で行っている"
    )]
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
        let preview = self.seek_preview_requests(window.scale_factor(), cx);
        let frame_w = layout::view_bound(width, window.scale_factor());
        let frame_h = layout::view_bound(height - top, window.scale_factor());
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
            let (retained, missing) = self.image_cache.update(cx, |cache, _| {
                cache.present(&current, &ratios);
                cache.prepare_view(&current, &groups, is_picking, |image| {
                    let _ = window.drop_image(image);
                })
            });
            self.service.request_images(&retained, &current, missing);
        }
        let (displayed, displayed_ratios, displayed_animations) = {
            let cache = self.image_cache.read(cx);
            let (displayed, displayed_ratios) = cache.displayed();
            let displayed = displayed.to_vec();
            let displayed_ratios = displayed_ratios.to_vec();
            let displayed_animations: Vec<_> = displayed
                .iter()
                .filter_map(|req| cache.animation(req).map(|frames| (req.clone(), frames)))
                .collect();
            (displayed, displayed_ratios, displayed_animations)
        };
        let now = Instant::now();
        let mut animated_images: Vec<(ImageRequest, Arc<RenderImage>)> = Vec::new();
        let earliest_next = self.image_pane.update(cx, |pane, _| {
            // Drop slots that are no longer displayed and release their GPU atlases.
            let mut i = 0;
            while i < pane.animations.len() {
                if !displayed.contains(&pane.animations[i].request) {
                    let removed = pane.animations.swap_remove(i);
                    if let Some(image) = removed.current_image {
                        let _ = window.drop_image(image);
                    }
                } else {
                    i += 1;
                }
            }
            // Register newly displayed animated GIFs.
            for (request, frames) in displayed_animations {
                if pane.animations.iter().any(|s| s.request == request) {
                    continue;
                }
                if frames.len() > 1 {
                    let delay = Duration::from_millis(frames[0].delay_ms.max(20) as u64);
                    pane.animations.push(SlotAnimation {
                        request,
                        frames,
                        index: 0,
                        next_at: now + delay,
                        current_image: None,
                    });
                }
            }
            // Advance any slots whose deadline has arrived.
            for slot in &mut pane.animations {
                if now >= slot.next_at {
                    slot.index = (slot.index + 1) % slot.frames.len();
                    let frame = &slot.frames[slot.index];
                    let delay = Duration::from_millis(frame.delay_ms.max(20) as u64);
                    slot.next_at = now + delay;
                    if let Some(buffer) = image::RgbaImage::from_raw(
                        frame.size[0] as u32,
                        frame.size[1] as u32,
                        frame.rgba.clone(),
                    ) {
                        let next_img = Arc::new(RenderImage::new(vec![image::Frame::new(buffer)]));
                        if let Some(old) = slot.current_image.replace(next_img) {
                            let _ = window.drop_image(old);
                        }
                    }
                }
                if let Some(img) = &slot.current_image {
                    animated_images.push((slot.request.clone(), img.clone()));
                }
            }
            pane.animations.iter().map(|s| s.next_at).min()
        });
        // Schedule a single async timer for the nearest next frame instant (no idle polling).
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
        for (request, rect) in displayed.iter().zip(rects) {
            let animated = animated_images
                .iter()
                .find(|(req, _)| req == request)
                .map(|(_, img)| img.clone());
            if let Some(image) = animated.or_else(|| cache.get(request)) {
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
        self.image_cache
            .update(cx, |cache, _| cache.present(&[], &[]));
        self.service.request_images(&[], &[], Vec::new());
        let media = self.service.view_model().media().clone();
        let media_error = media.error.as_ref().map(|e| e.to_string());
        if let Some(error) = media_error.or_else(|| self.service.view_model().error()) {
            return root.child(div().absolute().left(px(left)).top(px(top)).child(error));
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
                    .child(sidebar::media_icon()),
            );
        }
        root
    }
}
fn viewing_preview(viewing: bool, preview: &[pixhive_application::loading::ImageRequest]) -> bool {
    viewing && !preview.is_empty()
}
pub(super) fn in_maximize_band(x: f32, width: f32) -> bool {
    width > 0. && (0.15..0.85).contains(&(x / width))
}
pub(super) fn horizontal_command(key: &str, to_left: bool) -> ViewerCommand {
    match (to_left, key) {
        (true, "left") | (false, "right") => ViewerCommand::Next,
        _ => ViewerCommand::Previous,
    }
}
#[cfg(test)]
mod input_tests {
    use super::{ViewerCommand, horizontal_command, in_maximize_band};
    #[test]
    fn maximize_stays_in_the_center_band() {
        assert!(!in_maximize_band(149., 1000.));
        assert!(in_maximize_band(150., 1000.));
        assert!(in_maximize_band(849., 1000.));
        assert!(!in_maximize_band(850., 1000.));
        assert!(!in_maximize_band(10., 0.));
    }
    #[test]
    fn right_to_left_viewing_reverses_horizontal_keys() {
        assert_eq!(horizontal_command("left", true), ViewerCommand::Next);
        assert_eq!(horizontal_command("right", true), ViewerCommand::Previous);
        assert_eq!(horizontal_command("left", false), ViewerCommand::Previous);
        assert_eq!(horizontal_command("right", false), ViewerCommand::Next);
    }
}
