use gpui_kit::{
    App, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Window, div, px,
};

use crate::theme::PodpaneThemeExt;

#[derive(Debug, IntoElement)]
pub struct KeyCap {
    keys: SharedString,
}

impl KeyCap {
    pub fn new(keys: impl Into<SharedString>) -> Self {
        Self { keys: keys.into() }
    }
}

impl RenderOnce for KeyCap {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = &cx.podpane_theme().tokens;

        div()
            .h(px(18.0))
            .px(px(5.0))
            .rounded(tokens.radius_kbd)
            .bg(tokens.bg_selected)
            .border_1()
            .border_color(tokens.line_hairline)
            .flex()
            .items_center()
            .justify_center()
            .font_family("JetBrainsMono Nerd Font")
            .text_size(px(11.0))
            .line_height(px(16.0))
            .text_color(tokens.text_muted)
            .child(self.keys)
    }
}
