use super::*;

impl Viewer {
    pub(super) fn attach_media(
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
            self.image_pane
                .update(cx, |p, _| p.clear_media_frame(window));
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
                                    .child(text::MEDIA_PLAY_FAILED),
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
            if let Some(rect) = layout::placed(width - left, height - top, &[ratio], false)
                .first()
                .copied()
            {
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
            return root;
        }
        if !media.ready
            && let Some((ratio, image)) = self.image_pane.read(cx).retained_media_frame()
        {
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
            self.image_pane
                .update(cx, |p, _| p.clear_media_frame(window));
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
