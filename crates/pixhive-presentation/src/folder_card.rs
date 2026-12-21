use crate::{icons, theme};
use gpui::{prelude::*, *};
use std::sync::Arc;

pub(super) const RADIUS: f32 = theme::RADIUS_CARD;
pub(super) const LABEL_HEIGHT: f32 = 28.;
pub(super) const LABEL_HEIGHT_WITH_SUBTITLE: f32 = 42.;
pub(super) const PREVIEW_PAD: f32 = 6.;

pub(super) struct FolderCard {
    pub image: Option<Arc<RenderImage>>,
    pub title: String,
    pub subtitle: Option<String>,
    pub show_folder_icon: bool,
}

/// Applies the shared PixHive folder card pattern based on the list view:
/// uncropped `Contain` preview (or sand outline folder icon) above a bottom label bar.
pub(super) fn decorate(container: Stateful<Div>, card: FolderCard) -> Stateful<Div> {
    let label_h = if card.subtitle.is_some() {
        LABEL_HEIGHT_WITH_SUBTITLE
    } else {
        LABEL_HEIGHT
    };
    let preview = div()
        .relative()
        .flex_1()
        .w_full()
        .min_h_0()
        .p(px(PREVIEW_PAD))
        .flex()
        .items_center()
        .justify_center()
        .overflow_hidden()
        .child(if let Some(data) = card.image {
            img(data)
                .size_full()
                .rounded(px(theme::RADIUS_THUMB))
                .object_fit(ObjectFit::Contain)
                .into_any_element()
        } else {
            icons::folder_icon(true, false).into_any_element()
        });

    let title_row = if card.show_folder_icon {
        div()
            .w_full()
            .flex()
            .items_center()
            .gap_1()
            .child(icons::folder_icon(false, false))
            .child(
                div()
                    .flex_1()
                    .text_sm()
                    .text_color(rgb(theme::TEXT_NAV_ROOT))
                    .truncate()
                    .child(card.title),
            )
    } else {
        div()
            .w_full()
            .text_sm()
            .text_color(rgb(theme::TEXT_NAV_ROOT))
            .truncate()
            .child(card.title)
    };

    let label_bar = div()
        .flex_none()
        .h(px(label_h))
        .w_full()
        .px(px(6.))
        .flex()
        .flex_col()
        .justify_center()
        .child(title_row)
        .children(card.subtitle.map(|sub| {
            div()
                .w_full()
                .text_xs()
                .text_color(rgb(theme::TEXT_MUTED))
                .truncate()
                .child(sub)
        }));

    container
        .flex()
        .flex_col()
        .overflow_hidden()
        .child(preview)
        .child(label_bar)
}
