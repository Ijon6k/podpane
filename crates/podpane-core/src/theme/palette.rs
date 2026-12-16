use super::schema::{BackdropStyle, HexColor, PodpaneTheme, ThemeBase};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedPalette {
    pub bg_window: String,
    pub bg_shell: String,
    pub bg_elevated: String,
    pub bg_inset: String,
    pub bg_control: String,
    pub bg_hover: String,
    pub bg_selected: String,
    pub line_hairline: String,
    pub line_strong: String,
    pub overlay_scrim: String,
    pub text_primary: String,
    pub text_secondary: String,
    pub text_muted: String,
    pub text_on_accent: String,
    pub accent_default: String,
    pub accent_fg: String,
    pub accent_soft: String,
    pub status_green: String,
    pub status_green_soft: String,
    pub status_amber: String,
    pub status_amber_soft: String,
    pub status_amber_line: String,
    pub status_rose: String,
    pub status_rose_soft: String,
    pub chart_neutral: String,
    pub chart_slate: String,
    pub chart_track: String,
    pub syntax_key: String,
    pub syntax_string: String,
    pub syntax_number: String,
    pub syntax_comment: String,
}

impl PodpaneTheme {
    pub fn resolve_tokens(&self) -> ResolvedPalette {
        let accent = &self.accent;
        let (accent_fg, accent_soft) = match self.base {
            ThemeBase::Dark => (lighten_hex(accent, 0.28), accent.with_alpha_hex(0x29)),
            ThemeBase::Light => (darken_hex(accent, 0.16), accent.with_alpha_hex(0x1F)),
        };

        match self.base {
            ThemeBase::Dark => {
                let is_smoked = self.backdrop.style == BackdropStyle::Smoked;
                ResolvedPalette {
                    bg_window: if is_smoked { "#1D1E22" } else { "#0A0B0D" }.to_string(),
                    bg_shell: "#111215".to_string(),
                    bg_elevated: if is_smoked { "#17181C" } else { "#16181C" }.to_string(),
                    bg_inset: "#0C0D10".to_string(),
                    bg_control: if is_smoked { "#FFFFFF09" } else { "#FFFFFF08" }.to_string(),
                    bg_hover: if is_smoked { "#FFFFFF0D" } else { "#FFFFFF0A" }.to_string(),
                    bg_selected: if is_smoked { "#FFFFFF13" } else { "#FFFFFF11" }.to_string(),
                    line_hairline: if is_smoked { "#FFFFFF14" } else { "#FFFFFF11" }.to_string(),
                    line_strong: if is_smoked { "#FFFFFF24" } else { "#FFFFFF1F" }.to_string(),
                    overlay_scrim: "#0000007A".to_string(),
                    text_primary: if is_smoked { "#ECEEF2" } else { "#E8EAEE" }.to_string(),
                    text_secondary: if is_smoked { "#9CA0AA" } else { "#9BA1AD" }.to_string(),
                    text_muted: "#828998".to_string(),
                    text_on_accent: "#FFFFFF".to_string(),
                    accent_default: accent.as_str().to_string(),
                    accent_fg,
                    accent_soft,
                    status_green: "#22C55E".to_string(),
                    status_green_soft: "#22C55E1F".to_string(),
                    status_amber: "#F59E0B".to_string(),
                    status_amber_soft: "#F59E0B17".to_string(),
                    status_amber_line: "#F59E0B38".to_string(),
                    status_rose: "#EF4444".to_string(),
                    status_rose_soft: "#EF44441F".to_string(),
                    chart_neutral: "#FFFFFF24".to_string(),
                    chart_slate: "#4A5266".to_string(),
                    chart_track: "#FFFFFF0F".to_string(),
                    syntax_key: "#A3ACF5".to_string(),
                    syntax_string: "#8CCFA3".to_string(),
                    syntax_number: "#EDB769".to_string(),
                    syntax_comment: "#646A76".to_string(),
                }
            }
            ThemeBase::Light => ResolvedPalette {
                bg_window: "#E6E8EC".to_string(),
                bg_shell: "#F9FAFB".to_string(),
                bg_elevated: "#FFFFFF".to_string(),
                bg_inset: "#F1F3F6".to_string(),
                bg_control: "#00000006".to_string(),
                bg_hover: "#0000000A".to_string(),
                bg_selected: "#0000000F".to_string(),
                line_hairline: "#00000014".to_string(),
                line_strong: "#00000024".to_string(),
                overlay_scrim: "#0000004D".to_string(),
                text_primary: "#15171C".to_string(),
                text_secondary: "#525866".to_string(),
                text_muted: "#5F6673".to_string(),
                text_on_accent: "#FFFFFF".to_string(),
                accent_default: accent.as_str().to_string(),
                accent_fg,
                accent_soft,
                status_green: "#16A34A".to_string(),
                status_green_soft: "#16A34A1A".to_string(),
                status_amber: "#D97706".to_string(),
                status_amber_soft: "#D977061A".to_string(),
                status_amber_line: "#D9770638".to_string(),
                status_rose: "#DC2626".to_string(),
                status_rose_soft: "#DC26261A".to_string(),
                chart_neutral: "#00000020".to_string(),
                chart_slate: "#64748B".to_string(),
                chart_track: "#0000000F".to_string(),
                syntax_key: "#4338CA".to_string(),
                syntax_string: "#15803D".to_string(),
                syntax_number: "#B45309".to_string(),
                syntax_comment: "#8B919C".to_string(),
            },
        }
    }
}

fn lighten_hex(color: &HexColor, factor: f32) -> String {
    let (r, g, b) = color.to_rgb_tuple();
    let mix = |c: u8| -> u8 {
        let cf = f32::from(c);
        (cf + (255.0 - cf) * factor).round().clamp(0.0, 255.0) as u8
    };
    format!("#{:02X}{:02X}{:02X}", mix(r), mix(g), mix(b))
}

fn darken_hex(color: &HexColor, factor: f32) -> String {
    let (r, g, b) = color.to_rgb_tuple();
    let mix = |c: u8| -> u8 {
        let cf = f32::from(c);
        (cf * (1.0 - factor)).round().clamp(0.0, 255.0) as u8
    };
    format!("#{:02X}{:02X}{:02X}", mix(r), mix(g), mix(b))
}

fn relative_luminance(hex: &str) -> f64 {
    let trimmed = hex.trim_start_matches('#');
    if trimmed.len() < 6 {
        return 0.0;
    }
    let parse_chan = |range: std::ops::Range<usize>| -> f64 {
        let v = u8::from_str_radix(&trimmed[range], 16).unwrap_or(0) as f64 / 255.0;
        if v <= 0.03928 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * parse_chan(0..2) + 0.7152 * parse_chan(2..4) + 0.0722 * parse_chan(4..6)
}

pub fn contrast_ratio_hex(fg_hex: &str, bg_hex: &str) -> f64 {
    let l1 = relative_luminance(fg_hex);
    let l2 = relative_luminance(bg_hex);
    let (bright, dark) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
    (bright + 0.05) / (dark + 0.05)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_accent_never_changes_semantic_status_colors() {
        let base = PodpaneTheme::dark_obsidian();
        let mut customized = base.clone();
        customized.accent = HexColor::parse("#EC4899").expect("valid pink hex");

        let p1 = base.resolve_tokens();
        let p2 = customized.resolve_tokens();

        assert_ne!(p1.accent_default, p2.accent_default);
        assert_eq!(p1.status_green, p2.status_green);
        assert_eq!(p1.status_amber, p2.status_amber);
        assert_eq!(p1.status_rose, p2.status_rose);
        assert_eq!(p1.chart_neutral, p2.chart_neutral);
        assert_eq!(p1.chart_slate, p2.chart_slate);
        assert_eq!(p1.chart_track, p2.chart_track);
    }

    #[test]
    fn all_builtin_themes_meet_wcag_aa_contrast() {
        let themes = [
            PodpaneTheme::dark_obsidian(),
            PodpaneTheme::smoked_gray_matte(),
            PodpaneTheme::clean_light(),
            PodpaneTheme::islands_frosted(),
        ];

        for theme in themes {
            let palette = theme.resolve_tokens();
            for bg in [&palette.bg_shell, &palette.bg_elevated] {
                assert!(
                    contrast_ratio_hex(&palette.text_primary, bg) >= 4.5,
                    "primary contrast failed for {}",
                    theme.name
                );
                assert!(
                    contrast_ratio_hex(&palette.text_secondary, bg) >= 4.5,
                    "secondary contrast failed for {}",
                    theme.name
                );
                assert!(
                    contrast_ratio_hex(&palette.text_muted, bg) >= 4.5,
                    "muted contrast failed for {}: {}",
                    theme.name,
                    contrast_ratio_hex(&palette.text_muted, bg)
                );
            }
        }
    }
}
