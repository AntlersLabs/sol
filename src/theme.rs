//! Sol's Notion-like visual language: a warm neutral palette on top of Rune's tokens plus a
//! small typographic scale. Dark and light palettes share the same shape so views stay simple.

use rune::Color;
use rune::tok::TextStyle;

use crate::model::{Priority, ThemePref};

pub const SIDEBAR_W: f32 = 256.0;
/// Height of the Rune-drawn title bar used on Windows.
pub const WINDOWS_TITLEBAR_H: f32 = 36.0;
/// Comfortable reading width for note pages and lists.
pub const CONTENT_MAX_W: f32 = 760.0;

pub const PAGE_TITLE: TextStyle = TextStyle::new(34.0, 700.0).tracking(-0.5);
pub const TITLE_LG: TextStyle = TextStyle::new(26.0, 700.0).tracking(-0.3);
pub const TITLE_MD: TextStyle = TextStyle::new(18.0, 600.0);
pub const H1: TextStyle = TextStyle::new(23.0, 700.0).tracking(-0.25);
pub const H2: TextStyle = TextStyle::new(18.0, 600.0);
pub const H3: TextStyle = TextStyle::new(15.5, 600.0);
pub const H4: TextStyle = TextStyle::new(14.25, 600.0);
pub const H5: TextStyle = TextStyle::new(13.5, 600.0);
pub const H6: TextStyle = TextStyle::new(12.5, 600.0);
pub const BODY: TextStyle = TextStyle::new(14.0, 400.0);
pub const BODY_MD: TextStyle = TextStyle::new(13.5, 400.0);
pub const BODY_STRONG: TextStyle = TextStyle::new(14.0, 500.0);
pub const LABEL: TextStyle = TextStyle::new(12.5, 500.0);
pub const CAPTION: TextStyle = TextStyle::new(11.5, 400.0);
pub const SECTION: TextStyle = TextStyle::new(10.5, 600.0).tracking(1.0);
pub const SIDEBAR: TextStyle = TextStyle::new(13.5, 500.0);
pub const CLOCK: TextStyle = TextStyle::new(44.0, 600.0).tracking(-1.0);
pub const RING_TIME: TextStyle = TextStyle::new(62.0, 700.0).tracking(-1.6);
pub const MONO: TextStyle = TextStyle::new(13.0, 400.0).mono();
pub const MONO_SMALL: TextStyle = TextStyle::new(11.5, 400.0).mono();
pub const KBD: TextStyle = TextStyle::new(10.5, 500.0).mono();
pub const BUTTON: TextStyle = TextStyle::new(13.0, 500.0);
pub const BODY_EDIT: TextStyle = TextStyle::new(14.5, 400.0).lh(23.5);
pub const QUOTE_TEXT: TextStyle = TextStyle::new(15.0, 400.0).lh(23.0).italic();
pub const WORKSPACE: TextStyle = TextStyle::new(15.0, 600.0);
pub const SIDEBAR_SELECTED: TextStyle = TextStyle::new(13.5, 600.0);
pub const TIME_INPUT: TextStyle = TextStyle::new(28.0, 600.0).tracking(0.5);
pub const ALARM_TIME: TextStyle = TextStyle::new(24.0, 600.0).tracking(-0.3);

#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub dark: bool,
    pub sidebar: Color,
    pub canvas: Color,
    pub panel: Color,
    pub panel_hover: Color,
    pub panel_press: Color,
    pub subtle: Color,
    pub selected: Color,
    pub border: Color,
    pub border_strong: Color,
    pub text: Color,
    pub text_secondary: Color,
    pub text_tertiary: Color,
    pub accent: Color,
    pub accent_hover: Color,
    pub accent_press: Color,
    pub accent_soft: Color,
    pub on_accent: Color,
    pub danger: Color,
    pub danger_soft: Color,
    pub success: Color,
    pub shadow: Color,
    pub scrim: Color,
    pub priority: [Color; 4],
    pub code_bg: Color,
    pub quote_bar: Color,
    pub syntax_keyword: Color,
    pub syntax_string: Color,
    pub syntax_number: Color,
    pub syntax_comment: Color,
    pub syntax_function: Color,
    pub syntax_type: Color,
    pub syntax_tag: Color,
    pub syntax_attribute: Color,
    pub switch_off: Color,
    pub knob: Color,
    pub ring_backdrop: Color,
    pub brand: Color,
    pub on_brand: Color,
}

pub fn resolve_dark(pref: ThemePref, system_dark: bool) -> bool {
    match pref {
        ThemePref::Dark => true,
        ThemePref::Light => false,
        ThemePref::System => system_dark,
    }
}

pub fn palette(dark: bool) -> Palette {
    if dark {
        let accent = Color::srgb(0x5b8def);
        Palette {
            dark,
            sidebar: Color::srgb(0x151516),
            canvas: Color::srgb(0x1d1d1f),
            panel: Color::srgb(0x26262a),
            panel_hover: Color::srgb(0x2d2d32),
            panel_press: Color::srgb(0x35353b),
            subtle: Color::WHITE.alpha(0.045),
            selected: Color::srgb(0x2c2e35),
            border: Color::WHITE.alpha(0.075),
            border_strong: Color::WHITE.alpha(0.14),
            text: Color::srgb(0xececee),
            text_secondary: Color::srgb(0xa4a5ad),
            text_tertiary: Color::srgb(0x72737b),
            accent,
            accent_hover: Color::srgb(0x6f9cf4),
            accent_press: Color::srgb(0x4b7de0),
            accent_soft: accent.alpha(0.16),
            on_accent: Color::WHITE,
            danger: Color::srgb(0xe5645c),
            danger_soft: Color::srgb(0xe5645c).alpha(0.14),
            success: Color::srgb(0x55b97c),
            shadow: Color::BLACK.alpha(0.45),
            scrim: Color::BLACK.alpha(0.62),
            priority: [
                Color::srgb(0x6db3f2),
                Color::srgb(0xf0b45a),
                Color::srgb(0xf28a4b),
                Color::srgb(0xef5f63),
            ],
            code_bg: Color::srgb(0x2a2a30),
            quote_bar: Color::srgb(0x44454e),
            syntax_keyword: Color::srgb(0xc792ea),
            syntax_string: Color::srgb(0x9ece6a),
            syntax_number: Color::srgb(0xf0b45a),
            syntax_comment: Color::srgb(0x858a96),
            syntax_function: Color::srgb(0x82aaff),
            syntax_type: Color::srgb(0x7fdbca),
            syntax_tag: Color::srgb(0xf07178),
            syntax_attribute: Color::srgb(0xe5c07b),
            switch_off: Color::srgb(0x3a3b43),
            knob: Color::srgb(0xffffff),
            ring_backdrop: Color::srgb(0x111114),
            brand: Color::srgb(0xf0b04a),
            on_brand: Color::srgb(0x241a0c),
        }
    } else {
        let accent = Color::srgb(0x2f6fed);
        Palette {
            dark,
            sidebar: Color::srgb(0xf6f6f4),
            canvas: Color::srgb(0xffffff),
            panel: Color::srgb(0xf3f3f1),
            panel_hover: Color::srgb(0xebebe8),
            panel_press: Color::srgb(0xe1e1dd),
            subtle: Color::BLACK.alpha(0.042),
            selected: Color::srgb(0xeceef3),
            border: Color::BLACK.alpha(0.085),
            border_strong: Color::BLACK.alpha(0.15),
            text: Color::srgb(0x252528),
            text_secondary: Color::srgb(0x5f6068),
            text_tertiary: Color::srgb(0x8b8c94),
            accent,
            accent_hover: Color::srgb(0x1f5fd8),
            accent_press: Color::srgb(0x184fb6),
            accent_soft: accent.alpha(0.11),
            on_accent: Color::WHITE,
            danger: Color::srgb(0xd1493f),
            danger_soft: Color::srgb(0xd1493f).alpha(0.10),
            success: Color::srgb(0x2e9b5b),
            shadow: Color::BLACK.alpha(0.14),
            scrim: Color::BLACK.alpha(0.34),
            priority: [
                Color::srgb(0x2f7fc4),
                Color::srgb(0xb07612),
                Color::srgb(0xcf5f1c),
                Color::srgb(0xcf3b45),
            ],
            code_bg: Color::srgb(0xf2f2ef),
            quote_bar: Color::srgb(0xd3d3ce),
            syntax_keyword: Color::srgb(0x7c3aed),
            syntax_string: Color::srgb(0x2f7a43),
            syntax_number: Color::srgb(0xa65b12),
            syntax_comment: Color::srgb(0x7c7f89),
            syntax_function: Color::srgb(0x2559c4),
            syntax_type: Color::srgb(0x0f766e),
            syntax_tag: Color::srgb(0xb4233a),
            syntax_attribute: Color::srgb(0x8a5a00),
            switch_off: Color::srgb(0xc8c8c4),
            knob: Color::srgb(0xffffff),
            ring_backdrop: Color::srgb(0xf7f7f5),
            brand: Color::srgb(0xe8a23a),
            on_brand: Color::srgb(0x241a0c),
        }
    }
}

impl Palette {
    pub fn priority(&self, priority: Priority) -> Color {
        self.priority[priority.index()]
    }

    pub fn priority_soft(&self, priority: Priority) -> Color {
        self.priority(priority)
            .alpha(if self.dark { 0.17 } else { 0.13 })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn theme_preference_resolution() {
        assert!(resolve_dark(ThemePref::Dark, false));
        assert!(!resolve_dark(ThemePref::Light, true));
        assert!(resolve_dark(ThemePref::System, true));
        assert!(!resolve_dark(ThemePref::System, false));
        assert_eq!(ThemePref::Dark.next(), ThemePref::Light);
        assert_eq!(ThemePref::Light.next(), ThemePref::System);
        assert_eq!(ThemePref::System.next(), ThemePref::Dark);
    }

    #[test]
    fn palettes_have_distinct_priority_colors_and_contrast() {
        for dark in [true, false] {
            let p = palette(dark);
            assert_eq!(p.dark, dark);
            if dark {
                assert!(p.text.luminance() > p.canvas.luminance());
            } else {
                assert!(p.text.luminance() < p.canvas.luminance());
            }
            for i in 0..4 {
                for j in i + 1..4 {
                    assert_ne!(p.priority[i].hex(), p.priority[j].hex());
                }
            }
            // Primary text must be clearly lighter/darker than the canvas.
            let (text_l, canvas_l) = (p.text.luminance(), p.canvas.luminance());
            assert!(
                (text_l - canvas_l).abs() > 0.5,
                "text/canvas contrast too low (dark={dark})"
            );
        }
    }
}
