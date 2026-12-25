use crate::{icons, theme};
use gpui::{prelude::*, *};
use std::sync::Arc;

pub(super) const LABEL_HEIGHT: f32 = 28.;
pub(super) const LABEL_HEIGHT_WITH_SUBTITLE: f32 = 42.;
pub(super) const PREVIEW_PAD: f32 = 6.;

pub(super) struct FolderCard {
    pub image: Option<Arc<RenderImage>>,
    pub title: String,
    pub subtitle: Option<String>,
    pub show_folder_icon: bool,
}

/// Applies the shared Favum folder card pattern based on the list view:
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
                    .text_color(rgb(theme::text_nav_root()))
                    .truncate()
                    .child(card.title),
            )
    } else {
        div()
            .w_full()
            .text_sm()
            .text_color(rgb(theme::text_nav_root()))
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
                .text_color(rgb(theme::text_muted()))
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

pub(super) fn ext_chip(ext: String, overlay: bool) -> Div {
    let bg = if overlay {
        rgba((theme::bg_active() << 8) | 0xeb)
    } else {
        rgba((theme::bg_active() << 8) | 0xff)
    };
    div()
        .flex_none()
        .px(px(5.))
        .py(px(2.))
        .rounded(px(4.))
        .border_1()
        .border_color(rgb(theme::border_thumb_hover()))
        .bg(bg)
        .text_size(px(10.))
        .line_height(px(12.))
        .text_color(rgb(theme::text_secondary()))
        .child(ext)
}

/// Applies the shared bottom label bar to non-folder icon tiles (books, media, executables).
pub(super) fn decorate_icon_card(
    container: Stateful<Div>,
    icon: AnyElement,
    stem: String,
    ext: Option<String>,
) -> Stateful<Div> {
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
        .child(icon);

    let label_bar = div()
        .flex_none()
        .h(px(LABEL_HEIGHT))
        .w_full()
        .px(px(6.))
        .flex()
        .items_center()
        .gap_1()
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_sm()
                .text_color(rgb(theme::text_nav_root()))
                .truncate()
                .child(stem),
        )
        .children(ext.map(|e| ext_chip(e, false)));

    container
        .flex()
        .flex_col()
        .overflow_hidden()
        .child(preview)
        .child(label_bar)
}

/// Translucent bottom label overlay shown only while hovering an image tile.
pub(super) fn image_label_overlay(stem: String, ext: Option<String>, compact: bool) -> Div {
    let mut bar = div()
        .absolute()
        .left_0()
        .right_0()
        .bottom_0()
        .h(px(LABEL_HEIGHT))
        .px(px(6.))
        .flex()
        .items_center()
        .gap_1()
        .bg(rgba((theme::bg_seek_rail() << 8) | 0xdc));

    if compact {
        if let Some(e) = ext {
            bar = bar.justify_end().child(ext_chip(e, true));
        } else {
            bar = bar.child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_xs()
                    .text_color(rgb(theme::text_primary()))
                    .truncate()
                    .child(stem),
            );
        }
    } else {
        bar = bar
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_sm()
                    .text_color(rgb(theme::text_primary()))
                    .truncate()
                    .child(stem),
            )
            .children(ext.map(|e| ext_chip(e, true)));
    }
    bar
}
