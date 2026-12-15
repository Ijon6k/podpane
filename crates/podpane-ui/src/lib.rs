#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

use gpui_kit::*;

actions!(podpane, [Quit]);

#[derive(Debug)]
pub struct AppRoot;

impl AppRoot {
    pub fn new(_window: &mut Window, _cx: &mut Context<Self>) -> Self {
        Self
    }
}

impl Render for AppRoot {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .bg(rgb(0x0a0b0d))
            .text_color(rgb(0xe8eaee))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_1()
            .child(
                div()
                    .text_base()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(podpane_core::APP_NAME),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(0x646a76))
                    .child(format!("v{}", podpane_core::APP_VERSION)),
            )
    }
}
