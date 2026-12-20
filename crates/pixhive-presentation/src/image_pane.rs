use super::*;

pub(super) struct ImagePane {
    pub clicks: window::ImageClicks,
    pub direction: Direction,
    pub wheel_step: Option<Instant>,
    pub wheel_input: Option<Instant>,
    pub wheel_sum: f32,
    pub media_frame: Option<MediaFrame>,
    pub media_click: bool,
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
        }
    }
}

impl EventEmitter<ViewerCommand> for ImagePane {}

impl Viewer {
    pub(super) fn release_view_for_list(&mut self, cx: &mut Context<Self>) {
        if !self.service.view_model().state().viewing {
            self.image_cache
                .update(cx, |cache, _| cache.present(&[], &[]));
        }
    }
    #[allow(clippy::too_many_arguments)]
    pub(super) fn attach_images(
        &mut self,
        mut root: Stateful<Div>,
        window: &mut Window,
        left: f32,
        top: f32,
        width: f32,
        height: f32,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        if self.service.view_model().viewing_media() {
            return self.attach_media(root, window, left, top, width, height, cx);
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
            .then(|| self.service.view_model().error().map(str::to_string))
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
        let cache = self.image_cache.read(cx);
        let (displayed, displayed_ratios) = cache.displayed();
        let rects = layout::placed(
            width - left,
            height - top,
            displayed_ratios,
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
        for (request, rect) in displayed.iter().zip(rects) {
            if let Some(image) = cache.get(request) {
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
    #[allow(clippy::too_many_arguments)]
    fn attach_media(
        &mut self,
        mut root: Stateful<Div>,
        window: &mut Window,
        left: f32,
        top: f32,
        width: f32,
        height: f32,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        self.image_cache
            .update(cx, |cache, _| cache.present(&[], &[]));
        self.service.request_images(&[], &[], Vec::new());
        let media = self.service.view_model().media().clone();
        let media_error = media.error.as_ref().map(|e| e.to_string());
        if let Some(error) = media_error.as_deref().or(self.service.view_model().error()) {
            return root.child(
                div()
                    .absolute()
                    .left(px(left))
                    .top(px(top))
                    .child(error.to_string()),
            );
        }
        if media.has_video
            && let Some(image) = self.media_image(window, &media, cx)
        {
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
