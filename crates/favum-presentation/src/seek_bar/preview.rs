use super::super::layout::TrackRect;
use super::super::*;
use favum_application::loading::ImageRequest;

pub(super) struct SeekPreviewContext<'a> {
    pub(super) pointer_x: f32,
    pub(super) count: usize,
    pub(super) index: usize,
    pub(super) track: TrackRect,
    pub(super) footer_top: f32,
    pub(super) requests: &'a [ImageRequest],
}

const SEEK_LABEL_HEIGHT: f32 = 20.;

pub(super) fn seek_position_label(
    images: &std::ops::Range<usize>,
    total: usize,
    is_document: bool,
) -> String {
    let suffix = if is_document { "p" } else { "" };
    if total == 0 || images.start >= images.end {
        return format!("0/{total}{suffix}");
    }
    let first = images.start + 1;
    let last = images.end.min(total);
    if last > first {
        format!("{first}\u{2013}{last}/{total}{suffix}")
    } else {
        format!("{first}/{total}{suffix}")
    }
}

pub(super) fn attach_seek_preview(
    mut root: Stateful<Div>,
    service: &ViewerService,
    cache: &ImageCache,
    ctx: SeekPreviewContext<'_>,
) -> Stateful<Div> {
    let SeekPreviewContext {
        pointer_x,
        count,
        index,
        track,
        footer_top,
        requests,
    } = ctx;
    let mode = service.view_model().display_mode();
    let Some(unit) = service.state().preview_unit(mode, count, index) else {
        return root;
    };
    let mut ratios = [0.0f32; 2];
    let mut len = 0usize;
    for i in unit.images.clone().take(2) {
        ratios[len] = service
            .state()
            .metadata
            .get(i)
            .filter(|m| m.width > 0 && m.height > 0)
            .map(|m| m.width as f32 / m.height as f32)
            .unwrap_or(0.7);
        len += 1;
    }
    let reserve_h = SEEK_LABEL_HEIGHT + 12.;
    if len == 0 || track.width <= 4. || footer_top <= reserve_h {
        return root;
    }
    let mut preview_h = layout::SEEK_PREVIEW.min(footer_top - reserve_h);
    let mut widths = [0.0f32; 2];
    let mut total = 0.0f32;
    for i in 0..len {
        widths[i] = ratios[i] * preview_h;
        total += widths[i];
    }
    let max_w = track.width - 4.;
    if total > max_w {
        let fit = max_w / total;
        preview_h *= fit;
        total = 0.0;
        for i in 0..len {
            widths[i] = ratios[i] * preview_h;
            total += widths[i];
        }
    }
    let is_document = service.view_model().document_path().is_some();
    let label = seek_position_label(&unit.images, count, is_document);
    let card_w = total.max(56.);
    let origin = layout::preview_left(pointer_x, card_w, track.left + 2., track.width - 4.);
    let img_x_start = origin + (card_w - total) / 2.;
    let top = footer_top - 10. - SEEK_LABEL_HEIGHT - preview_h;
    let order = if len == 2 && mode != DisplayMode::ToRight {
        [1usize, 0usize]
    } else {
        [0usize, 1usize]
    };
    let mut x = img_x_start;
    root = root.child(
        div()
            .absolute()
            .left(px(origin - 2.))
            .top(px(top - 2.))
            .w(px(card_w + 4.))
            .h(px(preview_h + SEEK_LABEL_HEIGHT + 4.))
            .rounded(px(theme::RADIUS_SM))
            .border_1()
            .border_color(rgb(theme::border_popup()))
            .overflow_hidden()
            .bg(rgb(theme::bg_seek_rail()))
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .h(px(SEEK_LABEL_HEIGHT))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_xs()
                    .text_color(rgb(theme::text_primary()))
                    .whitespace_nowrap()
                    .child(label),
            ),
    );
    for &i in &order[..len] {
        let w = widths[i];
        root = root.child(
            div()
                .absolute()
                .left(px(x))
                .top(px(top))
                .w(px(w))
                .h(px(preview_h))
                .bg(rgb(theme::bg_seek_preview())),
        );
        if let Some(request) = requests.get(i) {
            let image = cache.get(request).or_else(|| {
                let resolved = cache.resolve(request);
                cache.get(&resolved)
            });
            if let Some(image) = image {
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

#[cfg(test)]
mod tests {
    use super::seek_position_label;

    #[test]
    fn formats_single_and_spread_seek_labels() {
        assert_eq!(seek_position_label(&(0..1), 180, false), "1/180");
        assert_eq!(seek_position_label(&(0..1), 180, true), "1/180p");
        assert_eq!(
            seek_position_label(&(41..43), 180, false),
            "42\u{2013}43/180"
        );
        assert_eq!(
            seek_position_label(&(41..43), 180, true),
            "42\u{2013}43/180p"
        );
        assert_eq!(seek_position_label(&(179..181), 180, false), "180/180");
    }
}
