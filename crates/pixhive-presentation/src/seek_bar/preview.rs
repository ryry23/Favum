use super::super::layout::TrackRect;
use super::super::*;
use pixhive_application::loading::ImageRequest;

pub(super) struct SeekPreviewContext<'a> {
    pub(super) pointer_x: f32,
    pub(super) count: usize,
    pub(super) index: usize,
    pub(super) track: TrackRect,
    pub(super) footer_top: f32,
    pub(super) requests: &'a [ImageRequest],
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
    let ratios: Vec<f32> = unit
        .images
        .clone()
        .map(|i| {
            service
                .state()
                .metadata
                .get(i)
                .filter(|m| m.width > 0 && m.height > 0)
                .map(|m| m.width as f32 / m.height as f32)
                .unwrap_or(0.7)
        })
        .collect();
    if ratios.is_empty() || track.width <= 4. || footer_top <= 12. {
        return root;
    }
    let mut preview_h = layout::SEEK_PREVIEW.min(footer_top - 12.);
    let mut widths: Vec<f32> = ratios.iter().map(|ratio| ratio * preview_h).collect();
    let mut total: f32 = widths.iter().sum();
    let max_w = track.width - 4.;
    if total > max_w {
        let fit = max_w / total;
        preview_h *= fit;
        widths = ratios.iter().map(|ratio| ratio * preview_h).collect();
        total = widths.iter().sum();
    }
    let origin = layout::preview_left(pointer_x, total, track.left + 2., track.width - 4.);
    let top = footer_top - 10. - preview_h;
    let order: Vec<usize> = if mode == DisplayMode::ToRight {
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
            .rounded(px(theme::RADIUS_CARD))
            .border_1()
            .border_color(rgb(theme::border_popup()))
            .overflow_hidden()
            .bg(rgb(theme::bg_seek_rail())),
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
                .bg(rgb(theme::bg_seek_preview())),
        );
        if let Some(request) = requests.get(i) {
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
