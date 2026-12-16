#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

mod assets;
mod crash;
mod logging;

use anyhow::Result;
use gpui_kit::component::TitleBar;
use gpui_kit::*;
use podpane_core::settings::load_settings_or_default;
use podpane_platform::AppPaths;
use podpane_ui::{AppRoot, Quit, apply_theme, bind_default_keys};

fn main() -> Result<()> {
    let paths = AppPaths::resolve()?;
    let _log_guard = logging::init(&paths.logs_dir)?;
    crash::install_panic_hook(paths.clone());

    let persisted_settings = load_settings_or_default(&paths.settings_file_path());
    let startup_theme = persisted_settings.theme;

    tracing::info!(
        version = podpane_core::APP_VERSION,
        logs_dir = %paths.logs_dir.display(),
        "starting Podpane"
    );

    gpui_kit::application()
        .with_assets(assets::PodpaneAssets)
        .run(move |cx| {
            gpui_kit::init(cx);
            let _ = cx.text_system().add_fonts(assets::embedded_fonts());
            apply_theme(startup_theme, None, cx);

            cx.on_action(|_: &Quit, cx| cx.quit());
            bind_default_keys(cx);

            let paths_for_window = paths;
            gpui_kit::open_window(window_options(), cx, move |window, cx| {
                let root = cx.new(|cx| AppRoot::new(window, cx));
                root.update(cx, |app_root, cx| {
                    app_root.state().update(cx, |state, _| {
                        state.load_persisted_settings(&paths_for_window);
                        #[cfg(feature = "dev-fixtures")]
                        state.load_dev_fixtures();
                    });
                    #[cfg(not(feature = "dev-fixtures"))]
                    {
                        app_root.trigger_host_refresh(cx);
                        app_root.start_live_telemetry_loop(cx);
                    }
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
