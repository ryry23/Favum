use super::*;

struct TabTipCardProps {
    name: String,
    progress: Option<String>,
    left: f32,
    card_width: f32,
    preview: Option<(f32, f32, Option<Arc<RenderImage>>)>,
}

fn render_tab_tip_card(props: TabTipCardProps) -> Div {
    let TabTipCardProps {
        name,
        progress,
        left,
        card_width,
        preview,
    } = props;
    let preview = preview.map(|(w, h, image)| {
        div()
            .relative()
            .flex_none()
            .w(px(w))
            .h(px(h))
            .overflow_hidden()
            .rounded(px(theme::RADIUS_PREVIEW))
            .bg(rgb(theme::bg_sidebar()))
            .children(image.map(|data| {
                img(data)
                    .absolute()
                    .left_0()
                    .top_0()
                    .w(px(w))
                    .h(px(h))
                    .object_fit(ObjectFit::Contain)
            }))
    });
    let footer = div()
        .w_full()
        .flex()
        .items_center()
        .justify_between()
        .gap_3()
        .text_xs()
        .child(
            div()
                .min_w_0()
                .truncate()
                .text_color(rgb(theme::text_white()))
                .child(name),
        )
        .children(progress.map(|text| {
            div()
                .flex_none()
                .text_color(rgb(theme::text_dim()))
                .child(text)
        }));
    ui::popup()
        .absolute()
        .top(px(HEIGHT + 4.))
        .left(px(left))
        .max_w(px(card_width))
        .p(px(6.))
        .flex()
        .flex_col()
        .gap(px(6.))
        .children(preview)
        .child(footer)
}

impl Viewer {
    pub(crate) fn tab_tip_card(
        &self,
        index: usize,
        width: f32,
        height: f32,
        left_origin: f32,
        tab_w: f32,
        preview_data: &TabPreview,
    ) -> Option<Div> {
        let preview_id = preview_data.id;
        let preview_image = preview_data.image.as_ref();
        if matches!(self.service.view_model().tab_kind(index), TabKind::Home) {
            return None;
        }
        let (left, limit) = tip_bounds(width, left_origin);
        let kind = self.service.view_model().tab_kind(index);
        let name = text::tab_label(kind, self.service.view_model().tab_name(index));
        let progress = self
            .service
            .view_model()
            .tab_progress(index)
            .map(|(cur, total)| {
                if kind == TabKind::Document {
                    format!("{cur}/{total}p")
                } else {
                    format!("{cur}/{total}")
                }
            });
        if !should_show_tab_tip(preview_id.is_some(), progress.is_some(), tab_w, &name) {
            return None;
        }
        let preview = preview_id.map(|_| {
            let w = PREVIEW_WIDTH.min((limit - 16.).max(1.));
            let h = PREVIEW_HEIGHT.min((height - HEIGHT - 72.).max(1.));
            (w, h, preview_image.cloned())
        });
        let card_width = if preview.is_some() {
            PREVIEW_WIDTH.min((limit - 16.).max(1.)) + 12.
        } else {
            limit
        };
        Some(render_tab_tip_card(TabTipCardProps {
            name,
            progress,
            left,
            card_width,
            preview,
        }))
    }
}

pub(super) struct TabContentProps {
    pub(super) kind: TabKind,
    pub(super) label: String,
    pub(super) active: bool,
    pub(super) compact: bool,
    pub(super) icon_size: f32,
}

pub(super) fn render_tab_content(props: TabContentProps) -> Div {
    div()
        .flex()
        .w_full()
        .items_center()
        .gap(px(if props.compact { 2. } else { TAB_GAP }))
        .child(tab_icon(props.kind, props.active, props.icon_size))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_sm()
                .whitespace_nowrap()
                .overflow_hidden()
                .child(props.label),
        )
}

pub(super) fn tab_fade(fade_bg: u32, show_close: bool, compact: bool) -> Div {
    let fade_right = if show_close {
        tab_close_slot(compact)
    } else {
        0.
    };
    let fade_width = if compact { 12. } else { 22. };
    div()
        .absolute()
        .top_0()
        .bottom_0()
        .right(px(fade_right))
        .w(px(fade_width))
        .bg(linear_gradient(
            90.,
            linear_color_stop(rgba(fade_bg << 8), 0.),
            linear_color_stop(rgb(fade_bg), 1.),
        ))
}

pub(super) fn tab_close_cover(fade_bg: u32, compact: bool) -> Div {
    div()
        .absolute()
        .top_0()
        .bottom_0()
        .right_0()
        .w(px(tab_close_slot(compact)))
        .bg(rgb(fade_bg))
}
