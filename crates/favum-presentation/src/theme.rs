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
    pub(super) bg_volume_active: u32,
    pub(super) bg_icon_hover: u32,
    pub(super) bg_title_button_hover: u32,
    pub(super) bg_title_button_pressed: u32,
    pub(super) bg_error: u32,
    pub(super) bg_tab_close_hover: u32,
    pub(super) bg_close_hover: u32,
    pub(super) bg_slider_track: u32,
    pub(super) bg_slider_thumb_active: u32,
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
    pub(super) text_warm: u32,
    pub(super) text_icon: u32,
    pub(super) text_dim: u32,
    pub(super) text_subtle: u32,
    pub(super) text_title_button: u32,
    pub(super) text_title_button_disabled: u32,
    pub(super) text_volume_button: u32,
    pub(super) text_volume_button_disabled: u32,

    pub(super) sand: u32,
    pub(super) rule: u32,
}

/// D. クールスレート（既定）
const SLATE: Palette = Palette {
    bg_base: 0x181b20,
    bg_sidebar: 0x14171c,
    bg_active: 0x282e37,
    bg_hover: 0x1f242b,
    bg_nav_opened: 0x14171c,
    bg_nav_active: 0x282e37,
    bg_black: 0x000000,
    bg_list: 0x111317,
    bg_seek_rail: 0x101216,
    bg_footer_floating: 0x14171ce0,
    bg_home_card: 0x16191e,
    bg_seek_preview: 0x181b20,
    bg_popup: 0x1c2026,
    bg_nav_divider: 0x22272f,
    bg_home_divider: 0x22272f,
    bg_volume_active: 0x282e37,
    bg_icon_hover: 0x1f242b,
    bg_title_button_hover: 0x2a303a,
    bg_title_button_pressed: 0x343c47,
    bg_error: 0x422020,
    bg_tab_close_hover: 0x343c47,
    bg_close_hover: 0xc42b1c,
    bg_slider_track: 0x2f3641,
    bg_slider_thumb_active: 0xe9ecf2,
    bg_volume_fill: 0xd4dbe6,
    bg_volume_track: 0xe9ecf2c0,

    border_thumb_idle: 0x111317,
    border_home_card: 0x16191e,
    border_subtle: 0x22272f,
    border_popup: 0x2b313b,
    border_thumb_hover: 0x3d4654,

    text_primary: 0xe4e7ec,
    text_secondary: 0xbac1cc,
    text_muted: 0x818996,
    text_nav_root: 0xd8dde5,
    text_nav_child: 0xadb4c0,
    text_white: 0xf4f6f9,
    text_home_heading: 0xe0e4eb,
    text_warm: 0xcfd5df,
    text_icon: 0x79818f,
    text_dim: 0x8a92a0,
    text_subtle: 0x7d8696,
    text_title_button: 0xd8dde5,
    text_title_button_disabled: 0x525864,
    text_volume_button: 0xe0e4eb,
    text_volume_button_disabled: 0x4d535e,

    sand: 0xa8b5c4,
    rule: 0x22272f,
};

/// A. チャコール
const CHARCOAL: Palette = Palette {
    bg_base: 0x191918,
    bg_sidebar: 0x161615,
    bg_active: 0x2b2a28,
    bg_hover: 0x222220,
    bg_nav_opened: 0x161615,
    bg_nav_active: 0x2b2a28,
    bg_black: 0x000000,
    bg_list: 0x121211,
    bg_seek_rail: 0x10100f,
    bg_footer_floating: 0x161615e0,
    bg_home_card: 0x171716,
    bg_seek_preview: 0x191918,
    bg_popup: 0x1d1d1b,
    bg_nav_divider: 0x232220,
    bg_home_divider: 0x232220,
    bg_volume_active: 0x2b2a28,
    bg_icon_hover: 0x222220,
    bg_title_button_hover: 0x2e2d2b,
    bg_title_button_pressed: 0x3a3835,
    bg_error: 0x422020,
    bg_tab_close_hover: 0x3a3835,
    bg_close_hover: 0xc42b1c,
    bg_slider_track: 0x33322f,
    bg_slider_thumb_active: 0xedeae6,
    bg_volume_fill: 0xded9d2,
    bg_volume_track: 0xedeae6c0,

    border_thumb_idle: 0x121211,
    border_home_card: 0x171716,
    border_subtle: 0x232220,
    border_popup: 0x2b2a28,
    border_thumb_hover: 0x3a3835,

    text_primary: 0xe6e4e0,
    text_secondary: 0xbfbcb6,
    text_muted: 0x82807b,
    text_nav_root: 0xdcdad5,
    text_nav_child: 0xb4b1ac,
    text_white: 0xf5f3f0,
    text_home_heading: 0xe2dfda,
    text_warm: 0xd2cfc9,
    text_icon: 0x807d78,
    text_dim: 0x8e8b86,
    text_subtle: 0x6c6a66,
    text_title_button: 0xdcdad5,
    text_title_button_disabled: 0x55534f,
    text_volume_button: 0xe2dfda,
    text_volume_button_disabled: 0x4f4d49,

    sand: 0xc9baa8,
    rule: 0x232220,
};

/// C. ディープネイビー
const NAVY: Palette = Palette {
    bg_base: 0x141821,
    bg_sidebar: 0x11151d,
    bg_active: 0x242c3b,
    bg_hover: 0x1c222e,
    bg_nav_opened: 0x11151d,
    bg_nav_active: 0x242c3b,
    bg_black: 0x000000,
    bg_list: 0x0e1117,
    bg_seek_rail: 0x0c0f14,
    bg_footer_floating: 0x11151de0,
    bg_home_card: 0x131720,
    bg_seek_preview: 0x141821,
    bg_popup: 0x181d28,
    bg_nav_divider: 0x1d2430,
    bg_home_divider: 0x1d2430,
    bg_volume_active: 0x242c3b,
    bg_icon_hover: 0x1c222e,
    bg_title_button_hover: 0x262f3f,
    bg_title_button_pressed: 0x313c4f,
    bg_error: 0x422020,
    bg_tab_close_hover: 0x313c4f,
    bg_close_hover: 0xc42b1c,
    bg_slider_track: 0x2b3446,
    bg_slider_thumb_active: 0xe9eef5,
    bg_volume_fill: 0xcbd5e6,
    bg_volume_track: 0xe9eef5c0,

    border_thumb_idle: 0x0e1117,
    border_home_card: 0x131720,
    border_subtle: 0x1d2430,
    border_popup: 0x262f3f,
    border_thumb_hover: 0x364257,

    text_primary: 0xe3e8f0,
    text_secondary: 0xb4bfd1,
    text_muted: 0x7c889c,
    text_nav_root: 0xd6dde8,
    text_nav_child: 0xa8b3c4,
    text_white: 0xf2f5fa,
    text_home_heading: 0xdee4ee,
    text_warm: 0xcbd3e0,
    text_icon: 0x738096,
    text_dim: 0x8592a6,
    text_subtle: 0x636f82,
    text_title_button: 0xd6dde8,
    text_title_button_disabled: 0x4d5769,
    text_volume_button: 0xdee4ee,
    text_volume_button_disabled: 0x485263,

    sand: 0x9bb3d4,
    rule: 0x1d2430,
};

/// E. ディープモス
const MOSS: Palette = Palette {
    bg_base: 0x151916,
    bg_sidebar: 0x121513,
    bg_active: 0x262e28,
    bg_hover: 0x1d231f,
    bg_nav_opened: 0x121513,
    bg_nav_active: 0x262e28,
    bg_black: 0x000000,
    bg_list: 0x0f1210,
    bg_seek_rail: 0x0d100e,
    bg_footer_floating: 0x121513e0,
    bg_home_card: 0x141815,
    bg_seek_preview: 0x151916,
    bg_popup: 0x191e1a,
    bg_nav_divider: 0x1f2621,
    bg_home_divider: 0x1f2621,
    bg_volume_active: 0x262e28,
    bg_icon_hover: 0x1d231f,
    bg_title_button_hover: 0x28302a,
    bg_title_button_pressed: 0x333d35,
    bg_error: 0x422020,
    bg_tab_close_hover: 0x333d35,
    bg_close_hover: 0xc42b1c,
    bg_slider_track: 0x2e3730,
    bg_slider_thumb_active: 0xeaf0eb,
    bg_volume_fill: 0xcfd9d1,
    bg_volume_track: 0xeaf0ebc0,

    border_thumb_idle: 0x0f1210,
    border_home_card: 0x141815,
    border_subtle: 0x1f2621,
    border_popup: 0x28302a,
    border_thumb_hover: 0x39453c,

    text_primary: 0xe3e8e4,
    text_secondary: 0xb5bfb7,
    text_muted: 0x7c877f,
    text_nav_root: 0xd6ded8,
    text_nav_child: 0xaab5ad,
    text_white: 0xf2f6f3,
    text_home_heading: 0xdee4df,
    text_warm: 0xcbd3cd,
    text_icon: 0x748077,
    text_dim: 0x869189,
    text_subtle: 0x646e67,
    text_title_button: 0xd6ded8,
    text_title_button_disabled: 0x4e5750,
    text_volume_button: 0xdee4df,
    text_volume_button_disabled: 0x48514a,

    sand: 0xa4b8a8,
    rule: 0x1f2621,
};

/// 以前の配色（Folio dark-* ベース）
const CURRENT: Palette = Palette {
    bg_base: 0x211f1e,
    bg_sidebar: 0x1d1b1a,
    bg_active: 0x373433,
    bg_hover: 0x2c2a28,
    bg_nav_opened: 0x1d1b1a,
    bg_nav_active: 0x373433,
    bg_black: 0x000000,
    bg_list: 0x151312,
    bg_seek_rail: 0x141311,
    bg_footer_floating: 0x1a1816e0,
    bg_home_card: 0x1a1817,
    bg_seek_preview: 0x211f1e,
    bg_popup: 0x24211e,
    bg_nav_divider: 0x2e2b29,
    bg_home_divider: 0x2e2b29,
    bg_volume_active: 0x39342f,
    bg_icon_hover: 0x2c2a28,
    bg_title_button_hover: 0x3f3a35,
    bg_title_button_pressed: 0x47423d,
    bg_error: 0x422020,
    bg_tab_close_hover: 0x47423d,
    bg_close_hover: 0xc42b1c,
    bg_slider_track: 0x3d3833,
    bg_slider_thumb_active: 0xf2eee8,
    bg_volume_fill: 0xe5dcd2,
    bg_volume_track: 0xf2eee8c0,

    border_thumb_idle: 0x151312,
    border_home_card: 0x1a1817,
    border_subtle: 0x2c2a28,
    border_popup: 0x35312c,
    border_thumb_hover: 0x4d453e,

    text_primary: 0xe7e1df,
    text_secondary: 0xc4bdb4,
    text_muted: 0x998f87,
    text_nav_root: 0xdfd9d4,
    text_nav_child: 0xb9b1aa,
    text_white: 0xf7f4ef,
    text_home_heading: 0xe8e2dc,
    text_warm: 0xd8d2cc,
    text_icon: 0x998f87,
    text_dim: 0x9c958c,
    text_subtle: 0x8f867e,
    text_title_button: 0xe5e0d9,
    text_title_button_disabled: 0x625d56,
    text_volume_button: 0xede7e1,
    text_volume_button_disabled: 0x58534c,

    sand: 0xd6c3b3,
    rule: 0x2e2b29,
};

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
pub(super) fn bg_seek_rail() -> u32 {
    active_palette().bg_seek_rail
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
pub(super) fn bg_volume_active() -> u32 {
    active_palette().bg_volume_active
}
pub(super) fn bg_icon_hover() -> u32 {
    active_palette().bg_icon_hover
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
pub(super) fn text_warm() -> u32 {
    active_palette().text_warm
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
pub(super) fn text_title_button_disabled() -> u32 {
    active_palette().text_title_button_disabled
}
pub(super) fn text_volume_button() -> u32 {
    active_palette().text_volume_button
}
pub(super) fn text_volume_button_disabled() -> u32 {
    active_palette().text_volume_button_disabled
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

pub(super) const RADIUS_TAB: f32 = 6.;
pub(super) const RADIUS_NAV: f32 = 6.;
pub(super) const RADIUS_SM: f32 = 8.;
pub(super) const RADIUS_THUMB: f32 = 8.;
pub(super) const RADIUS_UI: f32 = 16.;

pub(super) const BAR_HEIGHT: f32 = 28.;
pub(super) const ROW_HEIGHT: f32 = 28.;
pub(super) const NAV_PILL_INSET_X: f32 = 8.;
pub(super) const ICON_BUTTON_W: f32 = 24.;
pub(super) const ICON_BUTTON_H: f32 = 20.;
pub(super) const TOGGLE_W: f32 = 23.;

pub(super) const FONT_UI: &str = "Meiryo";
pub(super) const FONT_ICON: &str = "Segoe MDL2 Assets";
pub(super) const TEXT_SIZE_SM: f32 = 12.;
pub(super) const TEXT_SIZE_NAV: f32 = 13.;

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
}
