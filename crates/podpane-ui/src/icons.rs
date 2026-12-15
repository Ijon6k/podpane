use gpui_kit::assets::IconName;
use gpui_kit::component::Icon;
use gpui_kit::{Hsla, Pixels, SharedString, Styled, svg};

pub const PODPANE_LOGO_PATH: &str = "icons/podpane-logo.svg";

pub fn lucide_icon(name: IconName, size: Pixels, color: Hsla) -> Icon {
    Icon::new(name).w(size).h(size).text_color(color)
}

pub fn logo_mark(size: Pixels) -> impl gpui_kit::IntoElement {
    svg()
        .path(SharedString::from(PODPANE_LOGO_PATH))
        .size(size)
        .flex_shrink_0()
}
