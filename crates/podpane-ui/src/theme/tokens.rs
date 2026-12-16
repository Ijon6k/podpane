use gpui_kit::{Hsla, Pixels, Rgba, px};
use podpane_core::theme::{PodpaneTheme, ResolvedPalette, UiDensity};

#[derive(Debug, Clone)]
pub struct UiTokens {
    pub bg_window: Hsla,
    pub bg_shell: Hsla,
    pub bg_elevated: Hsla,
    pub bg_inset: Hsla,
    pub bg_control: Hsla,
    pub bg_hover: Hsla,
    pub bg_selected: Hsla,
    pub line_hairline: Hsla,
    pub line_strong: Hsla,
    pub overlay_scrim: Hsla,
    pub text_primary: Hsla,
    pub text_secondary: Hsla,
    pub text_muted: Hsla,
    pub text_on_accent: Hsla,
    pub accent_default: Hsla,
    pub accent_fg: Hsla,
    pub accent_soft: Hsla,
    pub status_green: Hsla,
    pub status_green_soft: Hsla,
    pub status_amber: Hsla,
    pub status_amber_soft: Hsla,
    pub status_amber_line: Hsla,
    pub status_rose: Hsla,
    pub status_rose_soft: Hsla,
    pub chart_neutral: Hsla,
    pub chart_slate: Hsla,
    pub chart_track: Hsla,
    pub backdrop_a: Hsla,
    pub backdrop_b: Hsla,
    pub nav_height: Pixels,
    pub row_height: Pixels,
    pub radius_shell: Pixels,
    pub radius_card: Pixels,
    pub radius_control: Pixels,
    pub radius_kbd: Pixels,
    pub radius_bar: Pixels,
}

impl UiTokens {
    pub fn from_theme(theme: &PodpaneTheme, palette: &ResolvedPalette) -> Self {
        let (nav_height, row_height) = match theme.density {
            UiDensity::Compact => (px(28.0), px(34.0)),
            UiDensity::Default => (px(32.0), px(40.0)),
        };

        let brightness = theme.backdrop.brightness.clamp(0.0, 1.0);
        let backdrop_a =
            scale_brightness(parse_hex_hsla(theme.backdrop.color_a.as_str()), brightness);
        let backdrop_b =
            scale_brightness(parse_hex_hsla(theme.backdrop.color_b.as_str()), brightness);

        Self {
            bg_window: parse_hex_hsla(&palette.bg_window),
            bg_shell: parse_hex_hsla(&palette.bg_shell),
            bg_elevated: parse_hex_hsla(&palette.bg_elevated),
            bg_inset: parse_hex_hsla(&palette.bg_inset),
            bg_control: parse_hex_hsla(&palette.bg_control),
            bg_hover: parse_hex_hsla(&palette.bg_hover),
            bg_selected: parse_hex_hsla(&palette.bg_selected),
            line_hairline: parse_hex_hsla(&palette.line_hairline),
            line_strong: parse_hex_hsla(&palette.line_strong),
            overlay_scrim: parse_hex_hsla(&palette.overlay_scrim),
            text_primary: parse_hex_hsla(&palette.text_primary),
            text_secondary: parse_hex_hsla(&palette.text_secondary),
            text_muted: parse_hex_hsla(&palette.text_muted),
            text_on_accent: parse_hex_hsla(&palette.text_on_accent),
            accent_default: parse_hex_hsla(&palette.accent_default),
            accent_fg: parse_hex_hsla(&palette.accent_fg),
            accent_soft: parse_hex_hsla(&palette.accent_soft),
            status_green: parse_hex_hsla(&palette.status_green),
            status_green_soft: parse_hex_hsla(&palette.status_green_soft),
            status_amber: parse_hex_hsla(&palette.status_amber),
            status_amber_soft: parse_hex_hsla(&palette.status_amber_soft),
            status_amber_line: parse_hex_hsla(&palette.status_amber_line),
            status_rose: parse_hex_hsla(&palette.status_rose),
            status_rose_soft: parse_hex_hsla(&palette.status_rose_soft),
            chart_neutral: parse_hex_hsla(&palette.chart_neutral),
            chart_slate: parse_hex_hsla(&palette.chart_slate),
            chart_track: parse_hex_hsla(&palette.chart_track),
            backdrop_a,
            backdrop_b,
            nav_height,
            row_height,
            radius_shell: px(10.0),
            radius_card: px(8.0),
            radius_control: px(6.0),
            radius_kbd: px(4.0),
            radius_bar: px(2.0),
        }
    }
}

pub fn parse_hex_hsla(raw: &str) -> Hsla {
    let hex = raw.trim().trim_start_matches('#');
    let bytes = hex.as_bytes();
    let parse_pair = |start: usize, default: u8| -> f32 {
        let Some(slice) = bytes.get(start..start + 2) else {
            return f32::from(default) / 255.0;
        };
        let Ok(s) = std::str::from_utf8(slice) else {
            return f32::from(default) / 255.0;
        };
        let val = u8::from_str_radix(s, 16).unwrap_or(default);
        f32::from(val) / 255.0
    };

    let (r, g, b, a) = match bytes.len() {
        6 => (parse_pair(0, 0), parse_pair(2, 0), parse_pair(4, 0), 1.0),
        8 => (
            parse_pair(0, 0),
            parse_pair(2, 0),
            parse_pair(4, 0),
            parse_pair(6, 255),
        ),
        _ => (0.0, 0.0, 0.0, 1.0),
    };

    Rgba { r, g, b, a }.into()
}

fn scale_brightness(color: Hsla, brightness: f32) -> Hsla {
    let rgba = color.to_rgb();
    let factor = 0.45 + brightness * 0.85;
    Rgba {
        r: (rgba.r * factor).clamp(0.0, 1.0),
        g: (rgba.g * factor).clamp(0.0, 1.0),
        b: (rgba.b * factor).clamp(0.0, 1.0),
        a: rgba.a,
    }
    .into()
}
