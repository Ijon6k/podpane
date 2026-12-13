//! Small presentational building blocks shared by every page.
//!
//! Standard controls (Button/Input/Select/Checkbox/Switch) come from
//! `gpui-component`. Everything here is just layout + typography on top of the
//! ContainO palette.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::Icon;
use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::theme::{self, MONO};

pub fn ic(name: IconName) -> Icon {
    Icon::new(name)
}

pub fn ic_colored(name: IconName, hex: u32) -> Icon {
    Icon::new(name).text_color(theme::c(hex))
}

/// Surface card: `#13151B`, 1px `#1F232E`, 8px radius.
pub fn card() -> Div {
    div()
        .bg(theme::c(theme::SURFACE))
        .border_1()
        .border_color(theme::c(theme::BORDER))
        .rounded(px(8.))
}

/// Uppercase micro-section label.
pub fn caps(text: impl Into<SharedString>) -> Div {
    let text: SharedString = text.into();
    div()
        .text_size(px(9.5))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme::c(theme::MUTED))
        .child(text.as_ref().to_uppercase())
}

pub fn label(text: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(11.))
        .text_color(theme::c(theme::MUTED))
        .child(text.into())
}

pub fn micro(text: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(9.5))
        .text_color(theme::c(theme::MUTED))
        .child(text.into())
}

/// Monospace text (metrics, versions, ports, image names).
pub fn mono(text: impl Into<SharedString>) -> Div {
    mono_sized(text, 11.5)
}

pub fn mono_sized(text: impl Into<SharedString>, size: f32) -> Div {
    div()
        .font_family(MONO)
        .text_size(px(size))
        .text_color(theme::c(theme::TEXT))
        .child(text.into())
}

pub fn mono_muted(text: impl Into<SharedString>, size: f32) -> Div {
    div()
        .font_family(MONO)
        .text_size(px(size))
        .text_color(theme::c(theme::MUTED))
        .child(text.into())
}

/// 6px status dot.
pub fn dot(hex: u32) -> Div {
    div()
        .size(px(6.))
        .flex_shrink_0()
        .rounded(px(3.))
        .bg(theme::c(hex))
}

/// Rounded status pill with a leading dot.
pub fn dot_pill(text: impl Into<SharedString>, fg: u32, bg: u32, dot_color: u32) -> Div {
    div()
        .flex()
        .items_center()
        .gap_1()
        .px(px(7.))
        .py(px(2.5))
        .rounded(px(999.))
        .bg(theme::c(bg))
        .text_size(px(9.5))
        .font_weight(FontWeight::MEDIUM)
        .text_color(theme::c(fg))
        .child(dot(dot_color))
        .child(text.into())
}

pub fn pill(text: impl Into<SharedString>, fg: u32, bg: u32) -> Div {
    div()
        .px(px(7.))
        .py(px(2.5))
        .rounded(px(999.))
        .bg(theme::c(bg))
        .text_size(px(9.5))
        .font_weight(FontWeight::MEDIUM)
        .text_color(theme::c(fg))
        .child(text.into())
}

pub fn status_pill(running: bool) -> Div {
    if running {
        dot_pill("Running", theme::GREEN, theme::GREEN_SOFT, theme::GREEN)
    } else {
        dot_pill(
            "Stopped",
            theme::MUTED_BRIGHT,
            theme::ELEVATED,
            theme::MUTED,
        )
    }
}

pub fn engine_pill(engine_label: &'static str) -> Div {
    dot_pill(
        format!("{engine_label} detected"),
        theme::GREEN,
        theme::GREEN_SOFT,
        theme::GREEN,
    )
}

/// Versioned variant used by the header: "Podman 5.8.9 detected".
pub fn engine_pill_versioned(label: &str, version: &str) -> Div {
    dot_pill(
        format!("{label} {version} detected"),
        theme::GREEN,
        theme::GREEN_SOFT,
        theme::GREEN,
    )
}

/// Legend entry, e.g. "• Host 26.5G".
pub fn legend(hex: u32, text: impl Into<SharedString>) -> Div {
    div().flex().items_center().gap_1().child(dot(hex)).child(
        div()
            .text_size(px(9.5))
            .text_color(theme::c(theme::MUTED_BRIGHT))
            .child(text.into()),
    )
}

pub fn divider() -> Div {
    div().h(px(1.)).w_full().bg(theme::c(theme::BORDER))
}

/// Ghost icon button with a tooltip.
pub fn icon_btn(id: impl Into<ElementId>, icon: IconName, tip: &'static str) -> Button {
    Button::new(id)
        .ghost()
        .compact()
        .icon(ic(icon))
        .tooltip(tip.to_string())
}

/// Ghost icon button with a tinted icon (e.g. red trash).
pub fn icon_btn_tinted(
    id: impl Into<ElementId>,
    icon: IconName,
    tip: &'static str,
    hex: u32,
) -> Button {
    Button::new(id)
        .ghost()
        .compact()
        .icon(ic_colored(icon, hex))
        .tooltip(tip.to_string())
}

/// Labeled form field: label, input, optional monospace hint.
pub fn field(
    name: impl Into<SharedString>,
    input: &Entity<InputState>,
    hint: Option<&'static str>,
) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_1()
        .min_w_0()
        .child(
            div()
                .text_size(px(10.5))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme::c(theme::MUTED))
                .child(name.into()),
        )
        .child(Input::new(input).w_full())
        .when_some(hint, |this, hint| {
            this.child(
                div()
                    .font_family(MONO)
                    .text_size(px(9.))
                    .text_color(theme::c(theme::MUTED))
                    .child(hint),
            )
        })
}

/// Card section header with an optional right-hand element.
pub fn section_title(title: impl Into<SharedString>, right: Option<AnyElement>) -> Div {
    let mut row = div().flex().items_center().justify_between().gap_2().child(
        div()
            .text_size(px(12.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(theme::c(theme::TEXT))
            .child(title.into()),
    );

    if let Some(right) = right {
        row = row.child(right);
    }

    row
}

/// Key/value row used by the expanded container detail.
pub fn kv(label: impl Into<SharedString>, value: impl Into<SharedString>) -> Div {
    div()
        .flex()
        .items_center()
        .gap_1()
        .child(dot(theme::MUTED))
        .child(
            div()
                .text_size(px(9.5))
                .text_color(theme::c(theme::MUTED))
                .child(label.into()),
        )
        .child(
            div()
                .font_family(MONO)
                .text_size(px(10.5))
                .text_color(theme::c(theme::TEXT))
                .child(value.into()),
        )
}
