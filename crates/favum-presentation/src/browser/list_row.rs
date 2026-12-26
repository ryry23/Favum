use super::super::*;
use super::state::ListColWidths;
use super::tile::TileItem;
use favum_application::{
    browsing::{FolderContents, ListItemMeta},
    loading::ImageRequest,
};
use std::path::{Path, PathBuf};

const ROW_PAD_X: f32 = 12.;
const ROW_INSET_X: f32 = 8.;
const COL_GAP: f32 = 12.;

/// Returns the inner horizontal width available for list columns (excluding padding and gaps).
pub(super) fn col_content_width(pane_width: f32) -> f32 {
    (pane_width - (ROW_INSET_X + ROW_PAD_X) * 2. - COL_GAP * 3.).max(0.)
}

/// Returns `(thumb_edge, row_height, pitch)` for a stored `list_row_edge` step.
pub(crate) fn row_metrics(edge: u32) -> (f32, f32, f32) {
    match favum_application::settings::thumbnail_edge(edge) {
        96 => (36., 48., 48.),
        128 => (48., 60., 60.),
        160 => (64., 76., 76.),
        320 => (120., 132., 132.),
        448 => (168., 180., 180.),
        560 => (224., 236., 236.),
        _ => (88., 100., 100.),
    }
}

/// Returns `(name_px, sub_px)` for a stored `list_row_edge` step.
pub(crate) fn row_font_sizes(edge: u32) -> (f32, f32) {
    match favum_application::settings::thumbnail_edge(edge) {
        96 | 128 => (12., 12.),
        160 | 224 => (13., 12.),
        320 => (14., 12.),
        448 => (15., 13.),
        560 => (16., 13.),
        _ => (13., 12.),
    }
}

pub(super) fn format_size(bytes: Option<u64>) -> String {
    let Some(bytes) = bytes else {
        return text::LIST_META_EMPTY.into();
    };
    const KB: f64 = 1024.;
    const MB: f64 = KB * 1024.;
    const GB: f64 = MB * 1024.;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.1} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.0} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

pub(super) fn format_duration(secs: Option<u64>) -> Option<String> {
    secs.map(layout::format_duration_secs)
}

/// Convert UNIX seconds to UTC `YYYY-MM-DD` without external crates.
pub(super) fn format_date(secs: Option<i64>) -> String {
    let Some(secs) = secs else {
        return text::LIST_META_EMPTY.into();
    };
    let days = secs.div_euclid(86_400);
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02}")
}

pub(super) fn audio_tag_line(meta: Option<&ListItemMeta>) -> Option<String> {
    let meta = meta?;
    text::audio_subtitle(meta.artist.as_deref(), meta.album.as_deref())
}

fn display_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn row_extra(path: &Path, meta: Option<&ListItemMeta>, is_folder: bool) -> String {
    if is_folder {
        return text::LIST_META_EMPTY.into();
    }
    if let Some(duration) = format_duration(meta.and_then(|m| m.duration_secs)) {
        return duration;
    }
    path.extension()
        .map(|ext| ext.to_string_lossy().to_ascii_uppercase())
        .unwrap_or_else(|| text::LIST_META_EMPTY.into())
}

pub(super) struct ListRowLayout {
    pub(super) width: f32,
    pub(super) offset: f32,
    pub(super) thumb: f32,
    pub(super) row_height: f32,
    pub(super) pitch: f32,
    pub(super) name_font: f32,
    pub(super) sub_font: f32,
    pub(super) request_edge: u32,
    pub(super) cols: ListColWidths,
}

#[derive(Clone, Copy)]
enum RowKind {
    Folder,
    Executable,
    Document,
    Media,
    Image,
}

impl Viewer {
    pub(super) fn list_row_item(
        &mut self,
        c: &FolderContents,
        item: TileItem,
        layout: &ListRowLayout,
        image_wanted: &mut Vec<ImageRequest>,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let i = item.index;
        let path = c.path_at(i)?.to_path_buf();
        let kind = if c.folders.get(i).is_some() {
            RowKind::Folder
        } else if c.executable_index(i).is_some() {
            RowKind::Executable
        } else if c.document_index(i).is_some() {
            RowKind::Document
        } else if c.media_index(i).is_some() {
            RowKind::Media
        } else {
            RowKind::Image
        };
        let is_folder = matches!(kind, RowKind::Folder);
        let is_exec = matches!(kind, RowKind::Executable);
        let is_audio = matches!(kind, RowKind::Media) && favum_domain::media::is_audio(&path);

        self.service.request_item_meta(path.clone());
        let meta = self.service.view_model().item_meta(&path).cloned();

        let thumb = self.row_thumb(&path, kind, layout, image_wanted, cx);
        let name = display_name(&path);
        let tag_line = if is_audio {
            audio_tag_line(meta.as_ref())
        } else {
            None
        };
        let extra = row_extra(&path, meta.as_ref(), is_folder);
        let size = format_size(meta.as_ref().and_then(|m| m.size_bytes));
        let date = format_date(meta.as_ref().and_then(|m| m.modified_secs));

        let row = self
            .row_shell(i, layout, item.is_selected, path, is_exec, cx)
            .child(thumb)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .justify_center()
                    .child(
                        div()
                            .text_color(rgb(theme::text_primary()))
                            .text_size(px(layout.name_font))
                            .truncate()
                            .child(name),
                    )
                    .children(tag_line.map(|line| {
                        div()
                            .text_color(rgb(theme::text_secondary()))
                            .text_size(px(layout.sub_font))
                            .truncate()
                            .child(line)
                    })),
            )
            .child(
                div()
                    .flex_none()
                    .w(px(layout.cols.extra))
                    .text_size(px(layout.sub_font))
                    .text_color(rgb(theme::text_secondary()))
                    .truncate()
                    .child(extra),
            )
            .child(
                div()
                    .flex_none()
                    .w(px(layout.cols.size))
                    .text_size(px(layout.sub_font))
                    .text_color(rgb(theme::text_secondary()))
                    .truncate()
                    .child(size),
            )
            .child(
                div()
                    .flex_none()
                    .w(px(layout.cols.date))
                    .text_size(px(layout.sub_font))
                    .text_color(rgb(theme::text_muted()))
                    .truncate()
                    .child(date),
            );
        Some(row.into_any_element())
    }

    fn row_thumb(
        &mut self,
        path: &Path,
        kind: RowKind,
        layout: &ListRowLayout,
        image_wanted: &mut Vec<ImageRequest>,
        cx: &Context<Self>,
    ) -> Div {
        let request_edge = layout.request_edge;
        let content = match kind {
            RowKind::Folder => {
                let cache = self.image_cache.read(cx);
                let cover = self.service.view_model().cover_image(path).map(|p| {
                    cache.resolve(&self.service.request(
                        p.to_path_buf(),
                        request_edge,
                        request_edge,
                    ))
                });
                if cover.is_none() {
                    self.service.request_cover(path.to_path_buf());
                }
                let el = if let Some(image) = cover.as_ref().and_then(|req| cache.get(req)) {
                    img(image)
                        .size_full()
                        .rounded(px(theme::RADIUS_TAB))
                        .object_fit(ObjectFit::Cover)
                        .into_any_element()
                } else {
                    icons::folder_icon(false, false).into_any_element()
                };
                if let Some(req) = cover {
                    image_wanted.push(req);
                }
                el
            }
            RowKind::Document => {
                if layout.thumb < 60. {
                    icons::small_glyph_icon("\u{e736}", (layout.thumb * 0.45).clamp(14., 22.))
                        .into_any_element()
                } else {
                    icons::document_icon().into_any_element()
                }
            }
            RowKind::Image | RowKind::Media | RowKind::Executable => {
                let is_image = matches!(kind, RowKind::Image);
                let cache = self.image_cache.read(cx);
                let req = cache.resolve(&self.service.request(
                    path.to_path_buf(),
                    request_edge,
                    request_edge,
                ));
                let el = if let Some(image) = cache.get(&req) {
                    img(image)
                        .size_full()
                        .rounded(px(theme::RADIUS_TAB))
                        .object_fit(if is_image {
                            ObjectFit::Cover
                        } else {
                            ObjectFit::Contain
                        })
                        .into_any_element()
                } else if matches!(kind, RowKind::Executable) {
                    if layout.thumb < 60. {
                        icons::small_glyph_icon("\u{e756}", (layout.thumb * 0.45).clamp(14., 22.))
                            .into_any_element()
                    } else {
                        icons::executable_icon().into_any_element()
                    }
                } else if matches!(kind, RowKind::Media) {
                    if layout.thumb < 60. {
                        icons::small_glyph_icon("\u{e768}", (layout.thumb * 0.45).clamp(14., 22.))
                            .into_any_element()
                    } else {
                        icons::media_icon().into_any_element()
                    }
                } else {
                    div().size_full().into_any_element()
                };
                image_wanted.push(req);
                el
            }
        };
        div()
            .flex_none()
            .size(px(layout.thumb))
            .rounded(px(theme::RADIUS_TAB))
            .overflow_hidden()
            .bg(rgb(theme::bg_home_card()))
            .border_1()
            .border_color(rgb(theme::border_subtle()))
            .flex()
            .items_center()
            .justify_center()
            .child(content)
    }

    fn row_shell(
        &self,
        index: usize,
        layout: &ListRowLayout,
        is_selected: bool,
        path: PathBuf,
        is_exec: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let row_w = (layout.width - ROW_INSET_X * 2.).max(1.);
        let top = index as f32 * layout.pitch - layout.offset;
        let base = div()
            .id(("list-row", index))
            .absolute()
            .left(px(ROW_INSET_X))
            .top(px(top))
            .w(px(row_w))
            .h(px(layout.row_height))
            .px(px(ROW_PAD_X))
            .flex()
            .items_center()
            .gap(px(COL_GAP))
            .rounded(px(if is_selected { theme::RADIUS_TAB } else { 0. }))
            .when(is_selected, |d| {
                d.border_1().border_color(rgb(theme::sand()))
            })
            .when(!is_selected, |d| {
                d.border_b_1().border_color(rgb(theme::border_subtle()))
            })
            .bg(rgb(if is_selected {
                theme::bg_active()
            } else {
                theme::bg_list()
            }))
            .hover(move |s| {
                s.rounded(px(theme::RADIUS_TAB)).bg(rgb(if is_selected {
                    theme::bg_active()
                } else {
                    theme::bg_hover()
                }))
            })
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |v, event: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    v.open_list_menu(index, event.position, cx);
                }),
            );
        if is_exec {
            base.on_mouse_down(
                MouseButton::Left,
                cx.listener(move |v, event: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    if event.click_count == 2 {
                        v.command(ViewerCommand::LaunchExecutable(path.clone()), cx);
                    } else {
                        v.command(ViewerCommand::SelectItem(index), cx);
                    }
                }),
            )
        } else {
            base.on_mouse_down(
                MouseButton::Middle,
                cx.listener(move |v, _, _, cx| {
                    cx.stop_propagation();
                    v.command(ViewerCommand::BackgroundItem(index), cx);
                }),
            )
            .on_click(cx.listener(move |v, _, _, cx| {
                cx.stop_propagation();
                v.command(ViewerCommand::OpenItem(index), cx);
            }))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn row_metrics_scale_with_edge() {
        assert_eq!(row_metrics(96), (36., 48., 48.));
        assert_eq!(row_metrics(128), (48., 60., 60.));
        assert_eq!(row_metrics(160), (64., 76., 76.));
        assert_eq!(row_metrics(224), (88., 100., 100.));
        assert_eq!(row_metrics(320), (120., 132., 132.));
        assert_eq!(row_metrics(448), (168., 180., 180.));
        assert_eq!(row_metrics(560), (224., 236., 236.));
        assert_eq!(row_metrics(999), (88., 100., 100.));
    }

    #[::core::prelude::v1::test]
    fn row_font_sizes_scale_with_edge() {
        assert_eq!(row_font_sizes(96), (12., 12.));
        assert_eq!(row_font_sizes(128), (12., 12.));
        assert_eq!(row_font_sizes(160), (13., 12.));
        assert_eq!(row_font_sizes(224), (13., 12.));
        assert_eq!(row_font_sizes(320), (14., 12.));
        assert_eq!(row_font_sizes(448), (15., 13.));
        assert_eq!(row_font_sizes(560), (16., 13.));
        assert_eq!(row_font_sizes(999), (13., 12.));
    }

    #[::core::prelude::v1::test]
    fn formats_size_duration_and_date() {
        assert_eq!(format_size(None), "—");
        assert_eq!(format_size(Some(512)), "512 B");
        assert_eq!(format_size(Some(2048)), "2 KB");
        assert_eq!(format_size(Some(5 * 1024 * 1024)), "5.0 MB");
        assert_eq!(format_duration(None), None);
        assert_eq!(format_duration(Some(65)), Some("1:05".into()));
        assert_eq!(format_duration(Some(3665)), Some("1:01:05".into()));
        assert_eq!(format_date(None), "—");
        assert_eq!(format_date(Some(0)), "1970-01-01");
        assert_eq!(format_date(Some(1_767_225_600)), "2026-01-01");
    }

    #[::core::prelude::v1::test]
    fn audio_tag_line_handles_missing_fields() {
        assert_eq!(audio_tag_line(None), None);
        let both = ListItemMeta {
            artist: Some("Aoi".into()),
            album: Some("Midnight".into()),
            ..Default::default()
        };
        assert_eq!(audio_tag_line(Some(&both)), Some("Aoi — Midnight".into()));
        let artist_only = ListItemMeta {
            artist: Some("Aoi".into()),
            ..Default::default()
        };
        assert_eq!(audio_tag_line(Some(&artist_only)), Some("Aoi".into()));
        let album_only = ListItemMeta {
            album: Some("Midnight".into()),
            ..Default::default()
        };
        assert_eq!(audio_tag_line(Some(&album_only)), Some("Midnight".into()));
    }
}
