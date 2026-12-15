#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

pub mod components;
pub mod features;
pub mod icons;
pub mod overlays;
pub mod shell;
pub mod state;
pub mod theme;

use gpui_kit::{App, KeyBinding, actions};

pub use shell::AppRoot;
pub use state::{ActiveOverlay, AppRoute, AppState, SettingsTab};
pub use theme::{ThemeState, apply_theme, cycle_theme};

actions!(
    podpane,
    [
        Quit,
        ToggleSidebar,
        OpenCommandPalette,
        ToggleTheme,
        OpenSettings,
        ToggleDrawer,
        CloseOverlay,
    ]
);

pub fn bind_default_keys(cx: &mut App) {
    #[cfg(target_os = "macos")]
    cx.bind_keys([
        KeyBinding::new("cmd-q", Quit, None),
        KeyBinding::new("cmd-b", ToggleSidebar, None),
        KeyBinding::new("cmd-k", OpenCommandPalette, None),
        KeyBinding::new("cmd-,", OpenSettings, None),
        KeyBinding::new("cmd-`", ToggleDrawer, None),
        KeyBinding::new("escape", CloseOverlay, None),
    ]);
    #[cfg(not(target_os = "macos"))]
    cx.bind_keys([
        KeyBinding::new("ctrl-q", Quit, None),
        KeyBinding::new("ctrl-b", ToggleSidebar, None),
        KeyBinding::new("ctrl-k", OpenCommandPalette, None),
        KeyBinding::new("ctrl-,", OpenSettings, None),
        KeyBinding::new("ctrl-`", ToggleDrawer, None),
        KeyBinding::new("escape", CloseOverlay, None),
    ]);
}
