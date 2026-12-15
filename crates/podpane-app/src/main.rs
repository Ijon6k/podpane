#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

mod logging;

use anyhow::Result;
use gpui_kit::*;
use podpane_platform::AppPaths;
use podpane_ui::AppRoot;

fn main() -> Result<()> {
    let paths = AppPaths::resolve()?;
    let _log_guard = logging::init(&paths.logs_dir)?;

    tracing::info!(
        version = podpane_core::APP_VERSION,
        logs_dir = %paths.logs_dir.display(),
        "starting Podpane"
    );

    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(|cx| {
            gpui_kit::init(cx);
            cx.on_action(|_: &podpane_ui::Quit, cx| cx.quit());
            cx.bind_keys([
                #[cfg(target_os = "macos")]
                KeyBinding::new("cmd-q", podpane_ui::Quit, None),
                #[cfg(not(target_os = "macos"))]
                KeyBinding::new("ctrl-q", podpane_ui::Quit, None),
            ]);

            gpui_kit::open_window(window_options(), cx, |window, cx| {
                cx.new(|cx| AppRoot::new(window, cx))
            })
            .detach_and_log_err(cx);
        });

    Ok(())
}

fn window_options() -> WindowOptions {
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::from_corners(
            point(px(80.0), px(60.0)),
            point(px(1360.0), px(860.0)),
        ))),
        window_min_size: Some(size(px(1024.0), px(680.0))),
        app_id: Some(podpane_core::APP_ID.to_string()),
        titlebar: Some(TitlebarOptions {
            title: Some(podpane_core::APP_NAME.into()),
            appears_transparent: true,
            traffic_light_position: Some(point(px(14.0), px(12.0))),
        }),
        ..Default::default()
    }
}
