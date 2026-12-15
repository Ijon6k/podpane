#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

mod assets;
mod logging;

use anyhow::Result;
use gpui_kit::component::TitleBar;
use gpui_kit::*;
use podpane_core::theme::PodpaneTheme;
use podpane_platform::AppPaths;
use podpane_ui::{AppRoot, Quit, apply_theme, bind_default_keys};

fn main() -> Result<()> {
    let paths = AppPaths::resolve()?;
    let _log_guard = logging::init(&paths.logs_dir)?;

    tracing::info!(
        version = podpane_core::APP_VERSION,
        logs_dir = %paths.logs_dir.display(),
        "starting Podpane"
    );

    gpui_kit::application()
        .with_assets(assets::PodpaneAssets)
        .run(|cx| {
            gpui_kit::init(cx);
            let _ = cx.text_system().add_fonts(assets::embedded_fonts());
            apply_theme(PodpaneTheme::dark_obsidian(), None, cx);

            cx.on_action(|_: &Quit, cx| cx.quit());
            bind_default_keys(cx);

            gpui_kit::open_window(window_options(), cx, |window, cx| {
                let root = cx.new(|cx| AppRoot::new(window, cx));
                #[cfg(feature = "dev-fixtures")]
                root.update(cx, |app_root, cx| {
                    app_root
                        .state()
                        .update(cx, |state, _| state.load_dev_fixtures());
                });
                root
            })
            .detach_and_log_err(cx);
        });

    Ok(())
}

fn window_options() -> WindowOptions {
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::from_corners(
            point(px(60.0), px(40.0)),
            point(px(1500.0), px(940.0)),
        ))),
        window_min_size: Some(size(px(1024.0), px(680.0))),
        app_id: Some(podpane_core::APP_ID.to_string()),
        ..TitleBar::window_options()
    }
}
