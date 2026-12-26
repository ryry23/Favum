use crate::{nav_item, theme};
use gpui::{prelude::*, *};
use std::{path::Path, sync::Arc};

/// Extracts a display label from the last path component, falling back to the full path.
pub(super) fn file_name_label(path: &Path) -> String {
    path.file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned()
}

/// Splits a path's file name into `(stem, uppercase_ext)`.
/// Dotfiles without a trailing extension keep the full name as stem.
pub(super) fn file_name_parts(path: &Path) -> (String, Option<String>) {
    let mut label = file_name_label(path);
    match label.rfind('.') {
        Some(idx) if idx > 0 && idx + 1 < label.len() => {
            let ext = label[idx + 1..].to_ascii_uppercase();
            label.truncate(idx);
            (label, Some(ext))
        }
        _ => (label, None),
    }
}

/// Shared surface for floating panels (menus, popups, previews, dialogs).
pub(super) fn popup() -> Div {
    div()
        .bg(rgb(theme::bg_popup()))
        .border_1()
        .border_color(rgb(theme::border_popup()))
        .rounded(px(theme::RADIUS_UI))
}

/// Compact floating surface for tight overlays (volume slider, seek preview).
pub(super) fn compact_popup() -> Div {
    div()
        .bg(rgb(theme::bg_popup()))
        .border_1()
        .border_color(rgb(theme::border_popup()))
        .rounded(px(theme::RADIUS_SM))
}

/// Shared surface for hover tooltips.
pub(super) fn tooltip() -> Div {
    div()
        .bg(rgb(theme::bg_popup()))
        .border_1()
        .border_color(rgb(theme::border_popup()))
        .rounded(px(theme::RADIUS_SM))
        .text_size(px(theme::TEXT_SIZE_SM))
        .text_color(rgb(theme::text_primary()))
}

struct TextTooltip(String);

impl Render for TextTooltip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        tooltip().px_2().py_1().child(self.0.clone())
    }
}

pub(super) fn tip_view(text: impl Into<String>, cx: &mut App) -> AnyView {
    let text = text.into();
    cx.new(|_| TextTooltip(text)).into()
}

/// 1px horizontal divider using the shared rule color.
pub(super) fn h_divider() -> Div {
    div().h(px(1.)).bg(rgb(theme::rule()))
}

/// Small rounded icon button frame shared across action bars and breadcrumbs.
pub(super) fn small_icon_button(id: impl Into<ElementId>, w: f32, h: f32) -> Stateful<Div> {
    div()
        .id(id)
        .w(px(w))
        .h(px(h))
        .rounded(px(theme::RADIUS_SM))
        .flex()
        .items_center()
        .justify_center()
}

/// Outer row container that keeps horizontal inset around a sidebar navigation pill.
pub(super) fn nav_pill_frame(height: f32) -> Div {
    div()
        .relative()
        .flex_none()
        .h(px(height))
        .w_full()
        .px(px(theme::NAV_PILL_INSET_X))
        .bg(rgb(theme::bg_nav_opened()))
        .flex()
        .items_center()
}

/// Rounded pill background for a sidebar navigation row.
pub(super) fn nav_pill(id: impl Into<ElementId>, selected: bool) -> Stateful<Div> {
    div()
        .id(id)
        .relative()
        .flex_1()
        .h_full()
        .flex()
        .items_center()
        .rounded(px(theme::RADIUS_NAV))
        .text_size(px(theme::TEXT_SIZE_NAV))
        .bg(rgb(nav_item::nav_bg(selected)))
        .hover(|s| {
            if selected {
                s
            } else {
                s.bg(rgb(theme::bg_hover()))
            }
        })
}

/// Shared expand/collapse indicator for sidebar and tree rows.
pub(super) fn nav_toggle_button(
    id: impl Into<ElementId>,
    pending: bool,
    known_empty: bool,
    open: bool,
    on_toggle: impl Fn(&mut Window, &mut App) + 'static,
) -> AnyElement {
    if pending {
        return div()
            .w(px(theme::TOGGLE_W))
            .flex()
            .justify_center()
            .child(theme::ELLIPSIS)
            .into_any_element();
    }
    if known_empty {
        return div().w(px(theme::TOGGLE_W)).into_any_element();
    }
    div()
        .id(id)
        .w(px(theme::TOGGLE_W))
        .h_full()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(theme::RADIUS_SM))
        .text_color(rgb(theme::text_subtle()))
        .hover(|s| {
            s.bg(rgb(theme::bg_control_hover()))
                .text_color(rgb(theme::text_primary()))
        })
        .cursor_pointer()
        .child(if open { "▾" } else { "▸" })
        .on_click(move |_, window, cx| {
            on_toggle(window, cx);
        })
        .into_any_element()
}

/// Centered error card used across image, media, and folder error states.
pub(super) fn error_card(title: impl Into<SharedString>, detail: Option<String>) -> Div {
    let mut card = div()
        .max_w(px(460.))
        .px(px(20.))
        .py(px(16.))
        .rounded(px(theme::RADIUS_THUMB))
        .bg(rgb(theme::bg_home_card()))
        .border_1()
        .border_color(rgb(theme::border_subtle()))
        .flex()
        .flex_col()
        .items_center()
        .gap(px(8.))
        .child(
            div()
                .font_family(theme::FONT_ICON)
                .text_size(px(22.))
                .text_color(rgb(theme::text_muted()))
                .child(theme::ICON_WARNING),
        )
        .child(
            div()
                .text_size(px(theme::TEXT_SIZE_MD))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(theme::text_primary()))
                .text_center()
                .child(title.into()),
        );
    if let Some(detail) = detail.filter(|d| !d.is_empty()) {
        card = card.child(
            div()
                .text_size(px(theme::TEXT_SIZE_SM))
                .text_color(rgb(theme::text_dim()))
                .text_center()
                .child(detail),
        );
    }
    card
}

/// Centered error card overlay for a viewer or stage rectangle.
pub(super) fn error_card_overlay(
    left: f32,
    top: f32,
    width: f32,
    height: f32,
    title: impl Into<SharedString>,
    detail: Option<String>,
) -> Div {
    div()
        .absolute()
        .left(px(left))
        .top(px(top))
        .w(px(width.max(0.)))
        .h(px(height.max(0.)))
        .flex()
        .items_center()
        .justify_center()
        .p(px(24.))
        .child(error_card(title, detail))
}

/// Builds a `RenderImage` from raw BGRA/RGBA pixel bytes, rejecting zero-sized frames.
pub(super) fn render_image(
    width: usize,
    height: usize,
    bytes: Vec<u8>,
) -> Option<Arc<RenderImage>> {
    if width == 0 || height == 0 {
        return None;
    }
    let buffer = image::RgbaImage::from_raw(width as u32, height as u32, bytes)?;
    Some(Arc::new(RenderImage::new(vec![image::Frame::new(buffer)])))
}

#[cfg(test)]
mod tests {
    use super::file_name_parts;
    use std::path::Path;

    #[test]
    fn splits_stem_and_uppercase_extension() {
        assert_eq!(
            file_name_parts(Path::new(r"D:\photos\DSC_0142.arw")),
            ("DSC_0142".into(), Some("ARW".into()))
        );
        assert_eq!(
            file_name_parts(Path::new("archive.tar.gz")),
            ("archive.tar".into(), Some("GZ".into()))
        );
    }

    #[test]
    fn keeps_dotfiles_and_extensionless_names_as_stem() {
        assert_eq!(
            file_name_parts(Path::new(".gitignore")),
            (".gitignore".into(), None)
        );
        assert_eq!(
            file_name_parts(Path::new("README")),
            ("README".into(), None)
        );
        assert_eq!(
            file_name_parts(Path::new("trailing.")),
            ("trailing.".into(), None)
        );
    }
}
