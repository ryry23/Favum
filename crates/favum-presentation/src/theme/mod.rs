use std::sync::OnceLock;

#[derive(Clone, Copy)]
pub(super) struct Palette {
    pub(super) bg_base: u32,
    pub(super) bg_sidebar: u32,
    pub(super) bg_active: u32,
    pub(super) bg_hover: u32,
    pub(super) bg_nav_opened: u32,
    pub(super) bg_nav_active: u32,
    pub(super) bg_black: u32,
    pub(super) bg_list: u32,
    pub(super) bg_seek_rail: u32,
    pub(super) bg_footer_floating: u32,
    pub(super) bg_home_card: u32,
    pub(super) bg_seek_preview: u32,
    pub(super) bg_popup: u32,
    pub(super) bg_nav_divider: u32,
    pub(super) bg_home_divider: u32,
    pub(super) bg_title_button_hover: u32,
    pub(super) bg_title_button_pressed: u32,
    pub(super) bg_error: u32,
    pub(super) bg_tab_close_hover: u32,
    pub(super) bg_close_hover: u32,
    pub(super) bg_slider_track: u32,
    pub(super) bg_slider_thumb_active: u32,
    pub(super) bg_scrollbar_track: u32,
    pub(super) bg_scrollbar_thumb: u32,
    pub(super) bg_scrollbar_thumb_hover: u32,
    pub(super) bg_scrollbar_thumb_active: u32,
    pub(super) bg_volume_fill: u32,
    pub(super) bg_volume_track: u32,

    pub(super) border_thumb_idle: u32,
    pub(super) border_home_card: u32,
    pub(super) border_subtle: u32,
    pub(super) border_popup: u32,
    pub(super) border_thumb_hover: u32,

    pub(super) text_primary: u32,
    pub(super) text_secondary: u32,
    pub(super) text_muted: u32,
    pub(super) text_nav_root: u32,
    pub(super) text_nav_child: u32,
    pub(super) text_white: u32,
    pub(super) text_home_heading: u32,
    pub(super) text_icon: u32,
    pub(super) text_dim: u32,
    pub(super) text_subtle: u32,
    pub(super) text_title_button: u32,
    pub(super) text_title_button_disabled: u32,
    pub(super) text_volume_button: u32,

    pub(super) sand: u32,
    pub(super) rule: u32,
}

mod palettes;
use palettes::{CHARCOAL, CURRENT, MOSS, NAVY, SLATE};

pub(super) fn parse_palette(raw: &str) -> &'static Palette {
    for line in raw.lines() {
        let trimmed = line.split('#').next().unwrap_or("").trim();
        let trimmed = trimmed.split("//").next().unwrap_or("").trim();
        if trimmed.is_empty() {
            continue;
        }
        let value = if let Some((k, v)) = trimmed.split_once('=') {
            if !k.trim().eq_ignore_ascii_case("palette") {
                continue;
            }
            v.trim().trim_matches('"').trim_matches('\'')
        } else {
            trimmed.trim_matches('"').trim_matches('\'')
        };
        return match value.to_ascii_lowercase().as_str() {
            "charcoal" | "a" => &CHARCOAL,
            "navy" | "c" => &NAVY,
            "slate" | "d" => &SLATE,
            "moss" | "e" => &MOSS,
            "current" | "folio" | "warm" => &CURRENT,
            _ => &SLATE,
        };
    }
    &SLATE
}

static ACTIVE: OnceLock<&'static Palette> = OnceLock::new();

pub fn install_theme(raw: &str) {
    let _ = ACTIVE.set(parse_palette(raw));
}

fn active_palette() -> &'static Palette {
    ACTIVE.get_or_init(|| &SLATE)
}

pub(super) fn bg_base() -> u32 {
    active_palette().bg_base
}
pub(super) fn bg_sidebar() -> u32 {
    active_palette().bg_sidebar
}
pub(super) fn bg_active() -> u32 {
    active_palette().bg_active
}
pub(super) fn bg_hover() -> u32 {
    active_palette().bg_hover
}
pub(super) fn bg_nav_opened() -> u32 {
    active_palette().bg_nav_opened
}
pub(super) fn bg_nav_active() -> u32 {
    active_palette().bg_nav_active
}
pub(super) fn bg_black() -> u32 {
    active_palette().bg_black
}
pub(super) fn bg_list() -> u32 {
    active_palette().bg_list
}
pub(super) fn bg_footer_floating() -> u32 {
    active_palette().bg_footer_floating
}
pub(super) fn bg_home_card() -> u32 {
    active_palette().bg_home_card
}
pub(super) fn bg_seek_preview() -> u32 {
    active_palette().bg_seek_preview
}
pub(super) fn bg_popup() -> u32 {
    active_palette().bg_popup
}
pub(super) fn bg_nav_divider() -> u32 {
    active_palette().bg_nav_divider
}
pub(super) fn bg_home_divider() -> u32 {
    active_palette().bg_home_divider
}
pub(super) fn bg_title_button_hover() -> u32 {
    active_palette().bg_title_button_hover
}
pub(super) fn bg_title_button_pressed() -> u32 {
    active_palette().bg_title_button_pressed
}
pub(super) fn bg_error() -> u32 {
    active_palette().bg_error
}
pub(super) fn bg_tab_close_hover() -> u32 {
    active_palette().bg_tab_close_hover
}
pub(super) fn bg_close_hover() -> u32 {
    active_palette().bg_close_hover
}
pub(super) fn bg_slider_track() -> u32 {
    active_palette().bg_slider_track
}
pub(super) fn bg_slider_thumb_active() -> u32 {
    active_palette().bg_slider_thumb_active
}
pub(super) fn bg_scrollbar_track() -> u32 {
    active_palette().bg_scrollbar_track
}
pub(super) fn bg_scrollbar_thumb() -> u32 {
    active_palette().bg_scrollbar_thumb
}
pub(super) fn bg_scrollbar_thumb_hover() -> u32 {
    active_palette().bg_scrollbar_thumb_hover
}
pub(super) fn bg_scrollbar_thumb_active() -> u32 {
    active_palette().bg_scrollbar_thumb_active
}
pub(super) fn bg_volume_fill() -> u32 {
    active_palette().bg_volume_fill
}
pub(super) fn bg_volume_track() -> u32 {
    active_palette().bg_volume_track
}

pub(super) fn border_thumb_idle() -> u32 {
    active_palette().border_thumb_idle
}
pub(super) fn border_home_card() -> u32 {
    active_palette().border_home_card
}
pub(super) fn border_subtle() -> u32 {
    active_palette().border_subtle
}
pub(super) fn border_popup() -> u32 {
    active_palette().border_popup
}
pub(super) fn border_thumb_hover() -> u32 {
    active_palette().border_thumb_hover
}

pub(super) fn text_primary() -> u32 {
    active_palette().text_primary
}
pub(super) fn text_secondary() -> u32 {
    active_palette().text_secondary
}
pub(super) fn text_muted() -> u32 {
    active_palette().text_muted
}
pub(super) fn text_nav_root() -> u32 {
    active_palette().text_nav_root
}
pub(super) fn text_nav_child() -> u32 {
    active_palette().text_nav_child
}
pub(super) fn text_white() -> u32 {
    active_palette().text_white
}
pub(super) fn text_home_heading() -> u32 {
    active_palette().text_home_heading
}
pub(super) fn text_icon() -> u32 {
    active_palette().text_icon
}
pub(super) fn text_dim() -> u32 {
    active_palette().text_dim
}
pub(super) fn text_subtle() -> u32 {
    active_palette().text_subtle
}
pub(super) fn text_title_button() -> u32 {
    active_palette().text_title_button
}
pub(super) fn text_volume_button() -> u32 {
    active_palette().text_volume_button
}

pub(super) fn sand() -> u32 {
    active_palette().sand
}
pub(super) fn rule() -> u32 {
    active_palette().rule
}

pub(super) fn ext_chip_bg(overlay: bool) -> u32 {
    let alpha = if overlay { 0xeb } else { 0xff };
    (active_palette().bg_active << 8) | alpha
}

pub(super) fn image_label_overlay_bg() -> u32 {
    (active_palette().bg_seek_rail << 8) | 0xdc
}

pub(super) fn bg_toolbar() -> u32 {
    active_palette().bg_sidebar
}

pub(super) fn bg_control_hover() -> u32 {
    active_palette().bg_hover
}

pub(super) fn bg_modal_scrim() -> u32 {
    (active_palette().bg_black << 8) | 0xa8
}

pub(super) fn text_disabled() -> u32 {
    active_palette().text_title_button_disabled
}

pub(super) fn audio_overlay_title() -> u32 {
    active_palette().text_white
}

pub(super) fn audio_overlay_subtitle() -> u32 {
    active_palette().text_secondary
}

pub(super) const AUDIO_OVERLAY_SCRIM_CLEAR: u32 = 0x00000000;
pub(super) const AUDIO_OVERLAY_SCRIM_MID: u32 = 0x00000073;
pub(super) const AUDIO_OVERLAY_SCRIM_DARK: u32 = 0x000000eb;

pub(super) const RADIUS_XS: f32 = 4.;
pub(super) const RADIUS_TAB: f32 = 6.;
pub(super) const RADIUS_NAV: f32 = 6.;
pub(super) const RADIUS_SM: f32 = 8.;
pub(super) const RADIUS_THUMB: f32 = 8.;
pub(super) const RADIUS_PREVIEW: f32 = 10.;
pub(super) const RADIUS_UI: f32 = 16.;

pub(super) const OPACITY_DRAGGING: f32 = 0.45;

pub(super) const ROW_HEIGHT: f32 = 28.;
pub(super) const NAV_PILL_INSET_X: f32 = 8.;
pub(super) const TOGGLE_W: f32 = 23.;

pub(super) const FONT_UI: &str = "Meiryo";
pub(super) const FONT_ICON: &str = "Segoe MDL2 Assets";
pub(super) const TEXT_SIZE_XS: f32 = 10.;
pub(super) const TEXT_SIZE_SM: f32 = 12.;
pub(super) const TEXT_SIZE_NAV: f32 = 13.;
pub(super) const TEXT_SIZE_MD: f32 = 14.;
pub(super) const TEXT_SIZE_LG: f32 = 16.;

pub(super) const ICON_CLOSE: &str = "\u{e8bb}";
pub(super) const ICON_WARNING: &str = "\u{e783}";
pub(super) const ICON_FOLDER: &str = "\u{f12b}";
pub(super) const ELLIPSIS: &str = "…";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_palette_supports_key_value_comments_and_defaults_to_slate() {
        assert_eq!(parse_palette("").bg_base, SLATE.bg_base);
        assert_eq!(parse_palette("palette = slate").bg_base, SLATE.bg_base);
        assert_eq!(
            parse_palette("palette = charcoal").bg_base,
            CHARCOAL.bg_base
        );
        assert_eq!(
            parse_palette("# comment\npalette = navy").bg_base,
            NAVY.bg_base
        );
        assert_eq!(parse_palette("palette = moss").bg_base, MOSS.bg_base);
        assert_eq!(parse_palette("palette = current").bg_base, CURRENT.bg_base);
        assert_eq!(parse_palette("palette = \"A\"").bg_base, CHARCOAL.bg_base);
        assert_eq!(parse_palette("palette = C").bg_base, NAVY.bg_base);
        assert_eq!(parse_palette("palette = E").bg_base, MOSS.bg_base);
        assert_eq!(parse_palette("palette = unknown").bg_base, SLATE.bg_base);
    }

    fn luma(color: u32) -> u32 {
        let r = (color >> 16) & 0xff;
        let g = (color >> 8) & 0xff;
        let b = color & 0xff;
        r * 2126 + g * 7152 + b * 722
    }

    #[test]
    fn scrollbar_colors_increase_in_luminance_from_list_background() {
        for palette in [SLATE, CHARCOAL, NAVY, MOSS, CURRENT] {
            let bg = luma(palette.bg_list);
            let track = luma(palette.bg_scrollbar_track);
            let thumb = luma(palette.bg_scrollbar_thumb);
            let hover = luma(palette.bg_scrollbar_thumb_hover);
            let active = luma(palette.bg_scrollbar_thumb_active);
            assert!(bg < track, "track should be slightly brighter than bg_list");
            assert!(track < thumb, "thumb should be brighter than track");
            assert!(thumb < hover, "hover should be brighter than thumb");
            assert!(hover < active, "active should be brighter than hover");
        }
    }

    #[test]
    fn text_hierarchy_keeps_disabled_below_subtle_and_icon() {
        for palette in [SLATE, CHARCOAL, NAVY, MOSS, CURRENT] {
            assert!(
                luma(palette.text_title_button_disabled) < luma(palette.text_subtle),
                "disabled text should be dimmer than subtle text"
            );
            assert!(
                luma(palette.text_subtle) < luma(palette.text_icon),
                "subtle text should be dimmer than icon ink"
            );
        }
    }
}
