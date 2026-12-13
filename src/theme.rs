//! ContainO design system.
//!
//! The palette is applied as an override of `gpui-component`'s dark theme so
//! that every stock control (Button, Input, Select, Checkbox, Switch, ...)
//! picks up the same tokens as our hand-built surfaces and charts.

use gpui_kit::component::{Theme, ThemeMode};
use gpui_kit::{px, rgb, App, Hsla, Window, WindowBackgroundAppearance};
use std::sync::OnceLock;

use crate::settings::{Appearance, Backdrop};

// Canvas & surfaces
pub const CANVAS: u32 = 0x0D0E12;
pub const SURFACE: u32 = 0x13151B;
pub const SIDEBAR: u32 = 0x111318;
pub const BORDER: u32 = 0x1F232E;
pub const ELEVATED: u32 = 0x1A1D26;
pub const ACTIVE: u32 = 0x1E222D;
pub const INSET: u32 = 0x0B0C10;

// Text
pub const TEXT: u32 = 0xF3F4F6;
pub const MUTED: u32 = 0x717A8F;
pub const MUTED_BRIGHT: u32 = 0xA0A7B8;

// Accents
pub const GREEN: u32 = 0x10B981;
pub const GREEN_SOFT: u32 = 0x0F2A22;
pub const BLUE: u32 = 0x38BDF8;
pub const PURPLE: u32 = 0xA78BFA;
pub const SLATE: u32 = 0x64748B;
pub const AMBER: u32 = 0xF59E0B;
pub const TEAL: u32 = 0x2DD4BF;
pub const RED: u32 = 0xEF4444;
pub const WHITE: u32 = 0xFFFFFF;
pub const DARK_TEXT: u32 = 0x0D0E12;

pub const MONO: &str = "JetBrains Mono";

/// Hex -> themed color (used by every custom surface).
pub fn c(hex: u32) -> Hsla {
    rgb(hex).into()
}

/// Hex -> themed color with transparency.
pub fn c_alpha(hex: u32, alpha: f32) -> Hsla {
    let color: Hsla = rgb(hex).into();
    color.opacity(alpha.clamp(0.0, 1.0))
}

/// Applies the ContainO palette plus the user's appearance settings.
pub fn apply(cx: &mut App, window: &mut Window, appearance: &Appearance) {
    let background = match appearance.backdrop {
        Backdrop::Opaque => WindowBackgroundAppearance::Opaque,
        Backdrop::Blurred => WindowBackgroundAppearance::Blurred,
        Backdrop::Mica => WindowBackgroundAppearance::MicaBackdrop,
        Backdrop::MicaAlt => WindowBackgroundAppearance::MicaAltBackdrop,
    };
    window.set_background_appearance(background);

    install(cx);

    let palette = appearance.palette();
    let canvas_alpha = appearance.canvas_alpha();
    let sidebar_alpha = appearance.sidebar_alpha();

    Theme::update(cx, |theme| {
        let colors = &mut theme.colors;
        colors.background = c_alpha(palette.canvas, canvas_alpha);
        colors.sidebar = c_alpha(palette.sidebar, sidebar_alpha);
        colors.sidebar_border = c_alpha(BORDER, sidebar_alpha.max(0.35));
        colors.sidebar_accent = c_alpha(ACTIVE, canvas_alpha.max(0.45));
        colors.border = c_alpha(BORDER, 0.9);
        colors.input = c_alpha(ELEVATED, (canvas_alpha + 0.25).min(1.0));
        colors.ring = c(palette.accent);
        colors.info = c(palette.accent);
        colors.chart_1 = c(palette.accent);
        colors.progress_bar = c(palette.accent);
    });
}

pub fn install(cx: &mut App) {
    // Enumerating fonts is not free; cache the mono-font probe for the process
    // lifetime. Appearance changes call `install` again.
    static MONO_INSTALLED: OnceLock<bool> = OnceLock::new();
    let mono_installed = *MONO_INSTALLED.get_or_init(|| {
        cx.text_system()
            .all_font_names()
            .iter()
            .any(|name| name.to_ascii_lowercase().contains("jetbrains"))
    });

    Theme::change(ThemeMode::Dark, None, cx);

    Theme::update(cx, |theme| {
        theme.radius = px(8.);
        theme.radius_lg = px(12.);
        theme.font_size = px(13.);
        if mono_installed {
            theme.mono_font_family = MONO.into();
        }
        theme.mono_font_size = px(12.);
        theme.focus_ring = true;

        let colors = &mut theme.colors;

        colors.background = c(CANVAS);
        colors.foreground = c(TEXT);
        colors.border = c(BORDER);
        colors.input = c(ELEVATED);
        colors.ring = c(BLUE);

        // Surfaces & labels
        colors.muted = c(ELEVATED);
        colors.muted_foreground = c(MUTED);
        colors.popover = c(SURFACE);
        colors.popover_foreground = c(TEXT);
        colors.secondary = c(ELEVATED);
        colors.secondary_foreground = c(TEXT);
        colors.secondary_hover = c(ACTIVE);
        colors.accent = c(ACTIVE);
        colors.accent_foreground = c(TEXT);
        colors.selection = c(ACTIVE);

        // Sidebar tokens (used by the shell)
        colors.sidebar = c(SIDEBAR);
        colors.sidebar_foreground = c(MUTED_BRIGHT);
        colors.sidebar_accent = c(ACTIVE);
        colors.sidebar_accent_foreground = c(TEXT);
        colors.sidebar_border = c(BORDER);
        colors.sidebar_primary = c(TEXT);
        colors.sidebar_primary_foreground = c(DARK_TEXT);

        // Primary CTA: solid white on near-black text
        colors.primary = c(WHITE);
        colors.primary_foreground = c(DARK_TEXT);
        colors.primary_hover = c(0xE5E7EB);
        colors.primary_active = c(0xD1D5DB);

        // Status colors
        colors.success = c(GREEN);
        colors.success_foreground = c(DARK_TEXT);
        colors.success_hover = c(0x34D399);
        colors.success_active = c(0x059669);
        colors.warning = c(AMBER);
        colors.warning_foreground = c(DARK_TEXT);
        colors.danger = c(RED);
        colors.danger_foreground = c(WHITE);
        colors.danger_hover = c(0xF87171);
        colors.danger_active = c(0xDC2626);
        colors.info = c(BLUE);
        colors.info_foreground = c(DARK_TEXT);

        // Buttons
        colors.button = c(ELEVATED);
        colors.button_hover = c(ACTIVE);
        colors.button_active = c(0x272C3A);
        colors.button_foreground = c(TEXT);
        colors.button_primary = c(WHITE);
        colors.button_primary_hover = c(0xE5E7EB);
        colors.button_primary_active = c(0xD1D5DB);
        colors.button_primary_foreground = c(DARK_TEXT);
        colors.button_secondary = c(SURFACE);
        colors.button_secondary_foreground = c(TEXT);
        colors.button_danger = c(RED);
        colors.button_danger_hover = c(0xF87171);
        colors.button_danger_active = c(0xDC2626);
        colors.button_danger_foreground = c(WHITE);

        // Lists / tables
        colors.list = c(SURFACE);
        colors.list_hover = c(ELEVATED);
        colors.list_active = c(ACTIVE);
        colors.list_active_border = c(BORDER);

        // Charts
        colors.chart_1 = c(BLUE);
        colors.chart_2 = c(PURPLE);
        colors.chart_3 = c(SLATE);
        colors.chart_4 = c(AMBER);
        colors.chart_5 = c(TEAL);
        colors.chart_grid = c(BORDER);
        colors.progress_bar = c(BLUE);
        colors.scrollbar_thumb = c(0x2A2F3D);
        colors.scrollbar_thumb_hover = c(0x39404F);
    });
}
