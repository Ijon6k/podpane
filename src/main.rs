#![allow(dead_code)]

//! ContainO v2.0 — container management shell built on GPUI + GPUI Kit
//! (`gpui-component`'s styled layer).

mod app;
mod backend;
mod models;
mod settings;
mod theme;
mod ui;

use gpui_kit::prelude::*;
use gpui_kit::*;

fn main() {
    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(|cx| {
            gpui_kit::init(cx);
            // Theme + backdrop are applied by ContainO::new once appearance
            // settings are loaded.

            gpui_kit::open_window(window_options(), cx, |window, cx| {
                cx.new(|cx| app::ContainO::new(window, cx))
            })
            .detach_and_log_err(cx);
        });
}

fn window_options() -> WindowOptions {
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::from_corners(
            point(px(60.), px(60.)),
            point(px(1420.), px(940.)),
        ))),
        titlebar: Some(TitlebarOptions {
            title: Some("ContainO v2.0".into()),
            appears_transparent: false,
            traffic_light_position: None,
        }),
        ..Default::default()
    }
}
