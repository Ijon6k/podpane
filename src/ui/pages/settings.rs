//! Settings: themes (accent presets) and Windows backdrop/transparency.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::app::ContainO;
use crate::settings::{Appearance, Backdrop, ThemePreset};
use crate::theme;
use crate::ui::components::{card, dot, ic, micro, mono_sized, section_title};

pub fn render(app: &mut ContainO, _window: &mut Window, cx: &mut Context<ContainO>) -> AnyElement {
    div()
        .p(px(20.))
        .flex()
        .flex_col()
        .gap_4()
        .child(appearance_card(app, cx))
        .child(transparency_card(app, cx))
        .child(efficiency_card())
        .into_any_element()
}

// ---------------------------------------------------------------------------
// Theme accent + backdrop
// ---------------------------------------------------------------------------

fn appearance_card(app: &mut ContainO, cx: &mut Context<ContainO>) -> AnyElement {
    let current_backdrop = app.appearance.backdrop;
    let current_preset = app.appearance.preset;

    let mut presets = div().flex().items_center().flex_wrap().gap_2();
    for preset in ThemePreset::ALL {
        presets = presets.child(choice_chip(
            preset.label(),
            current_preset == preset,
            cx.listener(move |this, _: &ClickEvent, window, cx| {
                this.set_appearance(window, cx, move |appearance| {
                    appearance.preset = preset;
                });
            }),
        ));
    }

    let mut backdrops = div().flex().items_center().flex_wrap().gap_2();
    for backdrop in [
        Backdrop::Opaque,
        Backdrop::Blurred,
        Backdrop::Mica,
        Backdrop::MicaAlt,
    ] {
        backdrops = backdrops.child(choice_chip(
            backdrop.label(),
            current_backdrop == backdrop,
            cx.listener(move |this, _: &ClickEvent, window, cx| {
                this.set_appearance(window, cx, move |appearance| {
                    appearance.backdrop = backdrop;
                });
            }),
        ));
    }

    let mut card_body = card()
        .p(px(16.))
        .flex()
        .flex_col()
        .gap_3()
        .child(section_title(
            "Themes & appearance",
            Some(micro("Saved automatically").into_any_element()),
        ))
        .child(micro(
            "Accent presets drive the status color, ring, charts and active controls.",
        ))
        .child(
            div()
                .flex()
                .flex_col()
                .gap_2()
                .child(
                    div()
                        .text_size(px(10.5))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme::c(theme::MUTED))
                        .child("Accent theme"),
                )
                .child(presets),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap_2()
                .child(
                    div()
                        .text_size(px(10.5))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme::c(theme::MUTED))
                        .child("Window backdrop"),
                )
                .child(backdrops)
                .child(micro(current_backdrop.description())),
        );

    if !cfg!(target_os = "windows") {
        card_body = card_body.child(micro(
            "Blur and Mica are Windows-specific; other platforms may ignore the backdrop.",
        ));
    }

    // Windows does not expose a blur radius. Be explicit about what the
    // percentage sliders control.
    card_body
        .child(
            div()
                .flex()
                .items_start()
                .gap_2()
                .p(px(10.))
                .rounded(px(8.))
                .bg(theme::c(theme::INSET))
                .border_1()
                .border_color(theme::c(theme::BORDER))
                .child(dot(theme::AMBER))
                .child(micro(
                    "Windows exposes backdrop materials, not a blur radius. Blur strength scales the acrylic tint transparency so the effect is still adjustable.",
                )),
        )
        .into_any_element()
}

fn choice_chip(
    label: &'static str,
    active: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    div()
        .id(format!("chip-{label}"))
        .flex()
        .items_center()
        .h(px(28.))
        .px(px(11.))
        .rounded(px(7.))
        .border_1()
        .border_color(theme::c(if active { theme::GREEN } else { theme::BORDER }))
        .bg(theme::c(if active {
            theme::GREEN_SOFT
        } else {
            theme::SURFACE
        }))
        .text_size(px(11.))
        .font_weight(if active {
            FontWeight::MEDIUM
        } else {
            FontWeight::NORMAL
        })
        .text_color(theme::c(if active {
            theme::GREEN
        } else {
            theme::MUTED_BRIGHT
        }))
        .cursor_pointer()
        .hover(|style| style.bg(theme::c(theme::ELEVATED)))
        .child(label)
        .on_click(on_click)
        .into_any_element()
}

// ---------------------------------------------------------------------------
// Transparency sliders (percentage steppers)
// ---------------------------------------------------------------------------

fn transparency_card(app: &mut ContainO, cx: &mut Context<ContainO>) -> AnyElement {
    let window_opacity = app.appearance.window_opacity;
    let sidebar_opacity = app.appearance.sidebar_opacity;
    let blur = app.appearance.blur;
    let backdrop = app.appearance.backdrop;

    let mut body = card()
        .p(px(16.))
        .flex()
        .flex_col()
        .gap_3()
        .child(section_title(
            "Transparency",
            Some(mono_sized(format!("{} backdrop", backdrop.label()), 9.5).into_any_element()),
        ))
        .child(percent_row(
            "Window opacity",
            "How opaque the canvas surfaces are",
            window_opacity,
            |appearance| appearance.window_opacity,
            |appearance, value| appearance.window_opacity = value,
            cx,
        ))
        .child(percent_row(
            "Sidebar opacity",
            "Independent tint for the left rail",
            sidebar_opacity,
            |appearance| appearance.sidebar_opacity,
            |appearance, value| appearance.sidebar_opacity = value,
            cx,
        ))
        .child(percent_row(
            "Blur strength",
            "Higher values make the acrylic layer more translucent",
            blur,
            |appearance| appearance.blur,
            |appearance, value| appearance.blur = value,
            cx,
        ));

    if backdrop == Backdrop::Opaque {
        body = body.child(micro(
            "Choose Blur, Mica or Mica Alt above to see the transparency settings.",
        ));
    }

    body.child(
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_3()
            .pt(px(4.))
            .child(micro("Restores the default ContainO look."))
            .child(
                Button::new("appearance-reset")
                    .secondary()
                    .compact()
                    .icon(ic(IconName::RefreshCw))
                    .label("Reset")
                    .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                        this.reset_appearance(window, cx);
                    })),
            ),
    )
    .into_any_element()
}

fn percent_row(
    label: &'static str,
    description: &'static str,
    value: u8,
    get: fn(&Appearance) -> u8,
    set: fn(&mut Appearance, u8),
    cx: &mut Context<ContainO>,
) -> AnyElement {
    let decrease = Button::new(format!("dec-{label}"))
        .ghost()
        .compact()
        .icon(ic(IconName::Minus))
        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
            let next = get(&this.appearance).saturating_sub(5);
            this.set_appearance(window, cx, move |appearance| set(appearance, next));
        }));

    let increase = Button::new(format!("inc-{label}"))
        .ghost()
        .compact()
        .icon(ic(IconName::Plus))
        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
            let next = get(&this.appearance).saturating_add(5).min(100);
            this.set_appearance(window, cx, move |appearance| set(appearance, next));
        }));

    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_4()
        .py(px(4.))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(1.))
                .child(
                    div()
                        .text_size(px(11.5))
                        .text_color(theme::c(theme::TEXT))
                        .child(label),
                )
                .child(micro(description)),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap_1()
                .child(decrease)
                .child(
                    div()
                        .w(px(44.))
                        .flex()
                        .justify_center()
                        .font_family(theme::MONO)
                        .text_size(px(11.))
                        .text_color(theme::c(theme::TEXT))
                        .child(format!("{value}%")),
                )
                .child(increase),
        )
        .into_any_element()
}

// ---------------------------------------------------------------------------
// Efficiency notes
// ---------------------------------------------------------------------------

fn efficiency_card() -> AnyElement {
    card()
        .p(px(16.))
        .flex()
        .flex_col()
        .gap_2()
        .child(section_title("Sampling & memory", None))
        .child(bullet(
            "Host CPU/RAM sampled every 3s; engine stats every 6s.",
        ))
        .child(bullet(
            "Storage and prune data refreshed every 30s (or on demand).",
        ))
        .child(bullet("Chart histories keep the last 48 samples only."))
        .child(bullet("Logs and exec output are capped at 200 kB."))
        .child(bullet(
            "No image JSON dumps are parsed; prune sizes come from `system df`.",
        ))
        .into_any_element()
}

fn bullet(text: &'static str) -> AnyElement {
    div()
        .flex()
        .items_start()
        .gap_2()
        .child(dot(theme::BLUE))
        .child(micro(text))
        .into_any_element()
}
