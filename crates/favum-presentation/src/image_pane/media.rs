use super::*;

impl Viewer {
    pub(super) fn attach_media(
        &mut self,
        root: Stateful<Div>,
        window: &mut Window,
        placement: Placement,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        self.image_pane
            .update(cx, |pane, _| pane.clear_animations(window));
        self.image_cache.update(cx, |cache, _| {
            if !cache.is_empty() {
                cache.present(&[], &[]);
                cache.prepare(&[], &[], |image| {
                    let _ = window.drop_image(image);
                });
            }
        });
        self.service.request_images(&[], &[], Vec::new());
        let mut media = self.service.view_model().media().clone();
        // Release this local Arc reference before media_image consumes the frame via Arc::try_unwrap.
        media.bgra = None;
        let media_error = media.error.as_ref().map(text::error_message);
        if let Some(error) = media_error.or_else(|| {
            self.service
                .view_model()
                .error_ref()
                .map(text::error_message)
        }) {
            self.image_pane
                .update(cx, |p, _| p.clear_media_frame(window));
            return root.child(media_error_overlay(placement, error));
        }
        if let Some(image) = self.media_image(window, &media, cx) {
            return attach_media_frame(root, placement, image, &media);
        }
        if !media.ready
            && let Some((ratio, image)) = self.image_pane.read(cx).retained_media_frame()
        {
            return attach_retained_media_frame(root, placement, ratio, image);
        }
        if media.ready && !media.has_video {
            self.image_pane
                .update(cx, |p, _| p.clear_media_frame(window));
            return attach_audio_placeholder(root, placement, &media);
        }
        root
    }
}

fn attach_media_frame(
    mut root: Stateful<Div>,
    placement: Placement,
    image: Arc<RenderImage>,
    media: &favum_application::ports::MediaSnapshot,
) -> Stateful<Div> {
    let Placement {
        left,
        top,
        width,
        height,
    } = placement;
    let ratio = if media.height > 0 {
        media.width as f32 / media.height as f32
    } else {
        1.
    };
    if let Some(rect) = layout::placed(width - left, height - top, &[ratio], false)
        .first()
        .copied()
    {
        let cover_rect = [rect[0] + left, rect[1] + top, rect[2], rect[3]];
        root = root.child(
            img(image)
                .absolute()
                .left(px(cover_rect[0]))
                .top(px(cover_rect[1]))
                .w(px(cover_rect[2]))
                .h(px(cover_rect[3]))
                .object_fit(ObjectFit::Contain),
        );
        if let Some((title, subtitle)) = audio_overlay_lines(media) {
            let pane_w = (width - left).max(0.);
            let pane_h = (height - top).max(0.);
            root = root.child(audio_track_overlay(
                [left, top, pane_w, pane_h],
                title,
                subtitle,
            ));
        }
    }
    root
}

fn attach_retained_media_frame(
    root: Stateful<Div>,
    placement: Placement,
    ratio: f32,
    image: Arc<RenderImage>,
) -> Stateful<Div> {
    let Placement {
        left,
        top,
        width,
        height,
    } = placement;
    let rect = layout::placed(width - left, height - top, &[ratio], false)[0];
    root.child(
        img(image)
            .absolute()
            .left(px(rect[0] + left))
            .top(px(rect[1] + top))
            .w(px(rect[2]))
            .h(px(rect[3]))
            .object_fit(ObjectFit::Contain),
    )
}

fn attach_audio_placeholder(
    mut root: Stateful<Div>,
    placement: Placement,
    media: &favum_application::ports::MediaSnapshot,
) -> Stateful<Div> {
    let Placement {
        left,
        top,
        width,
        height,
    } = placement;
    let pane_w = (width - left).max(0.);
    let pane_h = (height - top).max(0.);
    let overlay = audio_overlay_lines(media);
    let mut icon_box = div()
        .absolute()
        .left(px(left))
        .top(px(top))
        .w(px(pane_w))
        .h(px(pane_h))
        .flex()
        .items_center()
        .justify_center();
    if overlay.is_some() {
        icon_box = icon_box.pb(px(36.));
    }
    root = root.child(icon_box.child(icons::media_icon()));
    if let Some((title, subtitle)) = overlay {
        root = root.child(audio_track_overlay(
            [left, top, pane_w, pane_h],
            title,
            subtitle,
        ));
    }
    root
}

fn audio_overlay_lines(
    media: &favum_application::ports::MediaSnapshot,
) -> Option<(String, Option<String>)> {
    if media.has_video || !favum_domain::media::is_audio(&media.path) {
        return None;
    }
    let title = media
        .title
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| {
            media
                .path
                .file_stem()
                .or_else(|| media.path.file_name())
                .map(|s| s.to_string_lossy().into_owned())
                .filter(|s| !s.trim().is_empty())
        })?;
    let subtitle = text::audio_subtitle(media.artist.as_deref(), media.album.as_deref());
    Some((title, subtitle))
}

fn audio_track_overlay(rect: [f32; 4], title: String, subtitle: Option<String>) -> Div {
    let [x, y, w, h] = rect;
    let outer_h = 120.0_f32.min(h);
    let inner_h = 72.0_f32.min(h);
    let mut text_box = div()
        .absolute()
        .left_0()
        .right_0()
        .bottom_0()
        .px(px(16.))
        .pb(px(12.))
        .w_full()
        .overflow_hidden()
        .flex()
        .flex_col()
        .child(
            div()
                .w_full()
                .truncate()
                .text_size(px(16.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(theme::AUDIO_OVERLAY_TITLE))
                .child(title),
        );
    if let Some(sub) = subtitle {
        text_box = text_box.child(
            div()
                .w_full()
                .mt(px(2.))
                .truncate()
                .text_size(px(12.))
                .text_color(rgb(theme::AUDIO_OVERLAY_SUBTITLE))
                .child(sub),
        );
    }
    div()
        .absolute()
        .left(px(x))
        .top(px(y))
        .w(px(w.max(0.)))
        .h(px(h.max(0.)))
        .overflow_hidden()
        .child(
            div()
                .absolute()
                .left_0()
                .right_0()
                .bottom_0()
                .h(px(outer_h.max(0.)))
                .bg(linear_gradient(
                    180.,
                    linear_color_stop(rgba(theme::AUDIO_OVERLAY_SCRIM_CLEAR), 0.),
                    linear_color_stop(rgba(theme::AUDIO_OVERLAY_SCRIM_MID), 1.),
                )),
        )
        .child(
            div()
                .absolute()
                .left_0()
                .right_0()
                .bottom_0()
                .h(px(inner_h.max(0.)))
                .bg(linear_gradient(
                    180.,
                    linear_color_stop(rgba(theme::AUDIO_OVERLAY_SCRIM_CLEAR), 0.),
                    linear_color_stop(rgba(theme::AUDIO_OVERLAY_SCRIM_DARK), 1.),
                )),
        )
        .child(text_box)
}

fn media_error_overlay(placement: Placement, error: String) -> Div {
    let Placement {
        left,
        top,
        width,
        height,
    } = placement;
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
        )
}

#[cfg(test)]
mod tests {
    use super::audio_overlay_lines;
    use favum_application::ports::MediaSnapshot;
    use std::path::PathBuf;

    fn audio_snapshot() -> MediaSnapshot {
        MediaSnapshot {
            path: PathBuf::from(r"C:\Music\03 - 言葉にせずとも.mp3"),
            has_video: false,
            ready: true,
            ..Default::default()
        }
    }

    #[test]
    fn overlay_uses_all_tags_when_present() {
        let mut s = audio_snapshot();
        s.title = Some("言葉にせずとも".into());
        s.artist = Some("SIX LOUNGE".into());
        s.album = Some("言葉にせずとも".into());
        assert_eq!(
            audio_overlay_lines(&s),
            Some((
                "言葉にせずとも".into(),
                Some("SIX LOUNGE — 言葉にせずとも".into())
            ))
        );
    }

    #[test]
    fn overlay_handles_missing_artist_or_album_without_separator() {
        let mut s = audio_snapshot();
        s.title = Some("Song".into());
        s.artist = Some("Artist".into());
        assert_eq!(
            audio_overlay_lines(&s),
            Some(("Song".into(), Some("Artist".into())))
        );

        s.artist = Some("   ".into());
        s.album = Some("Album".into());
        assert_eq!(
            audio_overlay_lines(&s),
            Some(("Song".into(), Some("Album".into())))
        );

        s.album = None;
        assert_eq!(audio_overlay_lines(&s), Some(("Song".into(), None)));
    }

    #[test]
    fn overlay_falls_back_to_file_stem_when_title_missing() {
        let mut s = audio_snapshot();
        s.title = Some("   ".into());
        s.artist = Some("SIX LOUNGE".into());
        assert_eq!(
            audio_overlay_lines(&s),
            Some(("03 - 言葉にせずとも".into(), Some("SIX LOUNGE".into())))
        );
    }

    #[test]
    fn overlay_skips_video_and_non_audio() {
        let mut video = audio_snapshot();
        video.has_video = true;
        assert_eq!(audio_overlay_lines(&video), None);

        let non_audio = MediaSnapshot {
            path: PathBuf::from(r"C:\Videos\clip.mp4"),
            has_video: false,
            ready: true,
            ..Default::default()
        };
        assert_eq!(audio_overlay_lines(&non_audio), None);
    }
}
