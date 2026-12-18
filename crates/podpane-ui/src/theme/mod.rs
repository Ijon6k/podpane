pub mod tokens;

use gpui_kit::component::{Theme as ComponentTheme, ThemeMode};
use gpui_kit::{
    App, Background, Global, SharedString, Window, linear_color_stop, linear_gradient, px,
};
use podpane_core::theme::{BackdropStyle, PodpaneTheme, ResolvedPalette, ThemeBase};

pub use tokens::UiTokens;

#[derive(Debug, Clone)]
pub struct ThemeState {
    pub theme: PodpaneTheme,
    pub palette: ResolvedPalette,
    pub tokens: UiTokens,
}

impl Global for ThemeState {}

impl ThemeState {
    pub fn from_theme(theme: PodpaneTheme) -> Self {
        let palette = theme.resolve_tokens();
        let tokens = UiTokens::from_theme(&theme, &palette);
        Self {
            theme,
            palette,
            tokens,
        }
    }

    pub fn window_background(&self) -> Background {
        match self.theme.backdrop.style {
            BackdropStyle::Flat => self.tokens.bg_window.into(),
            BackdropStyle::Smoked => linear_gradient(
                135.0,
                linear_color_stop(self.tokens.bg_window, 0.0),
                linear_color_stop(self.tokens.bg_shell, 1.0),
            ),
            BackdropStyle::Islands => linear_gradient(
                135.0,
                linear_color_stop(self.tokens.backdrop_a, 0.0),
                linear_color_stop(self.tokens.backdrop_b, 1.0),
            ),
        }
    }
}

pub trait PodpaneThemeExt {
    fn podpane_theme(&self) -> &ThemeState;
}

impl PodpaneThemeExt for App {
    fn podpane_theme(&self) -> &ThemeState {
        self.global::<ThemeState>()
    }
}

pub fn apply_theme(theme: PodpaneTheme, window: Option<&mut Window>, cx: &mut App) {
    let state = ThemeState::from_theme(theme);
    let tokens = state.tokens.clone();
    let mode = match state.theme.base {
        ThemeBase::Dark => ThemeMode::Dark,
        ThemeBase::Light => ThemeMode::Light,
    };

    cx.set_global(state);
    ComponentTheme::change(mode, window, cx);
    ComponentTheme::update(cx, |component| {
        component.font_family = SharedString::from("Plus Jakarta Sans");
        component.mono_font_family = SharedString::from("JetBrainsMono Nerd Font");
        component.font_size = px(13.0);
        component.mono_font_size = px(12.0);
        component.radius = tokens.radius_control;
        component.radius_lg = tokens.radius_card;

        component.colors.background = tokens.bg_shell;
        component.colors.foreground = tokens.text_primary;
        component.colors.muted = tokens.bg_control;
        component.colors.muted_foreground = tokens.text_muted;
        component.colors.border = tokens.line_hairline;
        component.colors.input = tokens.line_strong;
        component.colors.ring = tokens.accent_default;
        component.colors.primary = tokens.accent_default;
        component.colors.primary_foreground = tokens.text_on_accent;
        component.colors.secondary = tokens.bg_control;
        component.colors.secondary_foreground = tokens.text_primary;
        component.colors.accent = tokens.bg_selected;
        component.colors.accent_foreground = tokens.text_primary;
        component.colors.popover = tokens.bg_elevated;
        component.colors.popover_foreground = tokens.text_primary;
        component.colors.sidebar = tokens.bg_window;
        component.colors.sidebar_foreground = tokens.text_primary;
        component.colors.sidebar_border = tokens.line_hairline;
        component.colors.sidebar_accent = tokens.bg_selected;
        component.colors.sidebar_accent_foreground = tokens.text_primary;
        component.colors.sidebar_primary = tokens.accent_default;
        component.colors.sidebar_primary_foreground = tokens.text_on_accent;
        component.colors.title_bar = tokens.bg_window;
        component.colors.title_bar_border = tokens.line_hairline;
        component.colors.success = tokens.status_green;
        component.colors.warning = tokens.status_amber;
        component.colors.danger = tokens.status_rose;
    });
}

pub fn cycle_theme(window: &mut Window, cx: &mut App) {
    let current_name = cx.podpane_theme().theme.name.as_str();
    let next = match current_name {
        "Dark Obsidian" => PodpaneTheme::smoked_gray_matte(),
        "Smoked Gray Matte" => PodpaneTheme::clean_light(),
        "Clean Light" => PodpaneTheme::islands_frosted(),
        _ => PodpaneTheme::dark_obsidian(),
    };
    apply_theme(next, Some(window), cx);
}

pub fn theme_swatch_color(hex: &str) -> gpui_kit::Hsla {
    tokens::parse_hex_hsla(hex)
}
