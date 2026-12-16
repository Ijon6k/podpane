use gpui_kit::assets::IconName;
use gpui_kit::component::input::Input;
use gpui_kit::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, TestSupportExt as _, div, px,
};
use podpane_core::theme::{BackdropStyle, HexColor, PodpaneTheme, ThemeBase, UiDensity};

use crate::components::{BadgeTone, PaneButton, SectionCard, StatusBadge};
use crate::overlays::OverlayInputs;
use crate::state::{ActiveOverlay, AppState};
use crate::theme::{PodpaneThemeExt, apply_theme, theme_swatch_color};

pub fn render_appearance(
    state: &AppState,
    inputs: &OverlayInputs,
    cx: &mut Context<crate::shell::AppRoot>,
) -> AnyElement {
    let tokens = cx.podpane_theme().tokens.clone();
    let current = state.settings.theme.clone();
    let accent_input = inputs.custom_accent_input.clone();

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(14.0))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_size(px(12.5))
                        .text_color(tokens.text_secondary)
                        .child("Theme, backdrop, and accent presets"),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            PaneButton::new("settings-import-theme-btn", "Import JSON")
                                .secondary()
                                .compact_height()
                                .icon(IconName::FileCode)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    let current_json = this
                                        .state
                                        .read(cx)
                                        .settings
                                        .theme
                                        .to_json_pretty()
                                        .unwrap_or_default();
                                    this.theme_json_input.update(cx, |input, cx| {
                                        input.set_value(&current_json, window, cx);
                                    });
                                    this.state.update(cx, |s, _| {
                                        s.validate_theme_import_draft(&current_json);
                                        s.active_overlay = ActiveOverlay::ImportThemeJson;
                                    });
                                    cx.notify();
                                })),
                        )
                        .child(
                            PaneButton::new("settings-export-theme-btn", "Export JSON")
                                .primary()
                                .compact_height()
                                .icon(IconName::Copy)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let exported =
                                        this.state.update(cx, |s, _| s.export_current_theme_json());
                                    cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(
                                        exported,
                                    ));
                                    cx.notify();
                                })),
                        ),
                ),
        )
        .child(
            SectionCard::new("Theme Base & Density")
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_size(px(12.5))
                                .text_color(tokens.text_secondary)
                                .child("Theme Base"),
                        )
                        .child(
                            div()
                                .flex()
                                .gap(px(6.0))
                                .child(choice_pill(
                                    "theme-base-dark",
                                    "Dark",
                                    current.base == ThemeBase::Dark,
                                    cx.listener(|this, _, window, cx| {
                                        let mut theme = PodpaneTheme::dark_obsidian();
                                        theme.density = this.state.read(cx).settings.theme.density;
                                        apply_theme(theme.clone(), Some(window), cx);
                                        this.state.update(cx, |s, _| {
                                            s.settings.theme = theme;
                                            s.persist_settings();
                                        });
                                        cx.notify();
                                    }),
                                    cx,
                                ))
                                .child(choice_pill(
                                    "theme-base-light",
                                    "Light",
                                    current.base == ThemeBase::Light,
                                    cx.listener(|this, _, window, cx| {
                                        let mut theme = PodpaneTheme::clean_light();
                                        theme.density = this.state.read(cx).settings.theme.density;
                                        apply_theme(theme.clone(), Some(window), cx);
                                        this.state.update(cx, |s, _| {
                                            s.settings.theme = theme;
                                            s.persist_settings();
                                        });
                                        cx.notify();
                                    }),
                                    cx,
                                )),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_size(px(12.5))
                                .text_color(tokens.text_secondary)
                                .child("UI Density"),
                        )
                        .child(
                            div()
                                .flex()
                                .gap(px(6.0))
                                .child(choice_pill(
                                    "theme-density-compact",
                                    "Compact (13px)",
                                    current.density == UiDensity::Compact,
                                    cx.listener(|this, _, window, cx| {
                                        let mut theme = this.state.read(cx).settings.theme.clone();
                                        theme.density = UiDensity::Compact;
                                        apply_theme(theme.clone(), Some(window), cx);
                                        this.state.update(cx, |s, _| {
                                            s.settings.theme = theme;
                                            s.persist_settings();
                                        });
                                        cx.notify();
                                    }),
                                    cx,
                                ))
                                .child(choice_pill(
                                    "theme-density-default",
                                    "Default (14px)",
                                    current.density == UiDensity::Default,
                                    cx.listener(|this, _, window, cx| {
                                        let mut theme = this.state.read(cx).settings.theme.clone();
                                        theme.density = UiDensity::Default;
                                        apply_theme(theme.clone(), Some(window), cx);
                                        this.state.update(cx, |s, _| {
                                            s.settings.theme = theme;
                                            s.persist_settings();
                                        });
                                        cx.notify();
                                    }),
                                    cx,
                                )),
                        ),
                ),
        )
        .child(
            SectionCard::new("Backdrop Style & Matte Gradient")
                .header_right(StatusBadge::new(
                    "Internal GPUI · No OS Blur",
                    BadgeTone::Accent,
                ))
                .child(
                    div()
                        .flex()
                        .gap(px(6.0))
                        .child(choice_pill(
                            "backdrop-flat",
                            "Flat",
                            current.backdrop.style == BackdropStyle::Flat,
                            cx.listener(|this, _, window, cx| {
                                let mut theme = this.state.read(cx).settings.theme.clone();
                                theme.backdrop.style = BackdropStyle::Flat;
                                apply_theme(theme.clone(), Some(window), cx);
                                this.state.update(cx, |s, _| {
                                    s.settings.theme = theme;
                                    s.persist_settings();
                                });
                                cx.notify();
                            }),
                            cx,
                        ))
                        .child(choice_pill(
                            "backdrop-islands",
                            "Islands",
                            current.backdrop.style == BackdropStyle::Islands,
                            cx.listener(|this, _, window, cx| {
                                let mut theme = this.state.read(cx).settings.theme.clone();
                                theme.backdrop.style = BackdropStyle::Islands;
                                apply_theme(theme.clone(), Some(window), cx);
                                this.state.update(cx, |s, _| {
                                    s.settings.theme = theme;
                                    s.persist_settings();
                                });
                                cx.notify();
                            }),
                            cx,
                        ))
                        .child(choice_pill(
                            "backdrop-smoked",
                            "Smoked Matte",
                            current.backdrop.style == BackdropStyle::Smoked,
                            cx.listener(|this, _, window, cx| {
                                let mut theme = this.state.read(cx).settings.theme.clone();
                                theme.backdrop.style = BackdropStyle::Smoked;
                                apply_theme(theme.clone(), Some(window), cx);
                                this.state.update(cx, |s, _| {
                                    s.settings.theme = theme;
                                    s.persist_settings();
                                });
                                cx.notify();
                            }),
                            cx,
                        )),
                )
                .child(
                    div().flex().items_center().gap(px(8.0)).children(
                        PodpaneTheme::preset_gradient_pairs()
                            .into_iter()
                            .enumerate()
                            .map(|(i, (name, col_a, col_b))| {
                                let color_a_preview = theme_swatch_color(col_a);
                                let color_b_preview = theme_swatch_color(col_b);
                                div()
                                    .id(("gradient-pair", i))
                                    .test_support()
                                    .px(px(10.0))
                                    .py(px(6.0))
                                    .rounded(tokens.radius_control)
                                    .bg(tokens.bg_inset)
                                    .border_1()
                                    .border_color(tokens.line_hairline)
                                    .cursor_pointer()
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        let mut theme = this.state.read(cx).settings.theme.clone();
                                        if let (Ok(a), Ok(b)) =
                                            (HexColor::parse(col_a), HexColor::parse(col_b))
                                        {
                                            theme.backdrop.style = BackdropStyle::Islands;
                                            theme.backdrop.color_a = a;
                                            theme.backdrop.color_b = b;
                                            apply_theme(theme.clone(), Some(window), cx);
                                            this.state.update(cx, |s, _| {
                                                s.settings.theme = theme;
                                                s.persist_settings();
                                            });
                                            cx.notify();
                                        }
                                    }))
                                    .flex()
                                    .items_center()
                                    .gap(px(6.0))
                                    .child(div().size(px(12.0)).rounded_full().bg(color_a_preview))
                                    .child(div().size(px(12.0)).rounded_full().bg(color_b_preview))
                                    .child(
                                        div()
                                            .text_size(px(11.5))
                                            .text_color(tokens.text_secondary)
                                            .child(name),
                                    )
                            }),
                    ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(tokens.text_muted)
                                .child(format!(
                                    "Brightness {:.0}% · Matte Noise {:.0}% (0–8%)",
                                    current.backdrop.brightness * 100.0,
                                    current.backdrop.noise * 100.0
                                )),
                        )
                        .child(
                            div()
                                .flex()
                                .gap(px(6.0))
                                .child(
                                    PaneButton::new("backdrop-bright-step", "Cycle Brightness")
                                        .ghost()
                                        .compact_height()
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            let mut theme =
                                                this.state.read(cx).settings.theme.clone();
                                            theme.backdrop.brightness = if theme.backdrop.brightness
                                                >= 0.8
                                            {
                                                0.25
                                            } else {
                                                (theme.backdrop.brightness + 0.2).clamp(0.0, 1.0)
                                            };
                                            apply_theme(theme.clone(), Some(window), cx);
                                            this.state.update(cx, |s, _| {
                                                s.settings.theme = theme;
                                                s.persist_settings();
                                            });
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    PaneButton::new("backdrop-noise-step", "Cycle Noise")
                                        .ghost()
                                        .compact_height()
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            let mut theme =
                                                this.state.read(cx).settings.theme.clone();
                                            theme.backdrop.noise = if theme.backdrop.noise >= 0.06 {
                                                0.0
                                            } else {
                                                (theme.backdrop.noise + 0.02).clamp(0.0, 0.08)
                                            };
                                            apply_theme(theme.clone(), Some(window), cx);
                                            this.state.update(cx, |s, _| {
                                                s.settings.theme = theme;
                                                s.persist_settings();
                                            });
                                            cx.notify();
                                        })),
                                ),
                        ),
                ),
        )
        .child(
            SectionCard::new("Accent Color")
                .header_right(StatusBadge::new(
                    "Status & metric colors remain locked",
                    BadgeTone::Green,
                ))
                .child(div().flex().items_center().gap(px(8.0)).children(
                    PodpaneTheme::preset_accents().into_iter().enumerate().map(
                        |(i, (name, hex_val))| {
                            let swatch = theme_swatch_color(hex_val);
                            let selected = current.accent.as_str() == hex_val;
                            div()
                                .id(("accent-swatch", i))
                                .test_support()
                                .h(px(28.0))
                                .px(px(10.0))
                                .rounded(tokens.radius_control)
                                .bg(tokens.bg_inset)
                                .border_1()
                                .border_color(if selected {
                                    tokens.accent_default
                                } else {
                                    tokens.line_hairline
                                })
                                .cursor_pointer()
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    if let Ok(hex) = HexColor::parse(hex_val) {
                                        let mut theme = this.state.read(cx).settings.theme.clone();
                                        theme.accent = hex;
                                        apply_theme(theme.clone(), Some(window), cx);
                                        this.state.update(cx, |s, _| {
                                            s.settings.theme = theme;
                                            s.persist_settings();
                                        });
                                        cx.notify();
                                    }
                                }))
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .child(div().size(px(12.0)).rounded_full().bg(swatch))
                                .child(
                                    div()
                                        .text_size(px(12.0))
                                        .text_color(tokens.text_primary)
                                        .child(name),
                                )
                        },
                    ),
                ))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(div().w(px(180.0)).child(Input::new(&accent_input)))
                        .child(
                            PaneButton::new("accent-apply-hex", "Apply HEX")
                                .secondary()
                                .compact_height()
                                .on_click(cx.listener(|this, _, window, cx| {
                                    let raw = this
                                        .custom_accent_input
                                        .read(cx)
                                        .value()
                                        .trim()
                                        .to_string();
                                    match HexColor::parse(&raw) {
                                        Ok(hex) => {
                                            let mut theme =
                                                this.state.read(cx).settings.theme.clone();
                                            theme.accent = hex;
                                            apply_theme(theme.clone(), Some(window), cx);
                                            this.state.update(cx, |s, _| {
                                                s.settings.theme = theme;
                                                s.persist_settings();
                                            });
                                        }
                                        Err(err) => {
                                            this.state.update(cx, |s, _| {
                                                s.status_notice = Some(err.to_string());
                                            });
                                        }
                                    }
                                    cx.notify();
                                })),
                        )
                        .child(
                            PaneButton::new("accent-reset-default", "Reset Default")
                                .ghost()
                                .compact_height()
                                .on_click(cx.listener(|this, _, window, cx| {
                                    let mut theme = this.state.read(cx).settings.theme.clone();
                                    theme.accent = PodpaneTheme::default_accent();
                                    apply_theme(theme.clone(), Some(window), cx);
                                    this.state.update(cx, |s, _| {
                                        s.settings.theme = theme;
                                        s.persist_settings();
                                    });
                                    cx.notify();
                                })),
                        ),
                ),
        )
        .into_any_element()
}

fn choice_pill(
    id: &'static str,
    label: &'static str,
    active: bool,
    on_click: impl Fn(&gpui_kit::ClickEvent, &mut gpui_kit::Window, &mut gpui_kit::App) + 'static,
    cx: &mut Context<crate::shell::AppRoot>,
) -> impl IntoElement {
    let tokens = &cx.podpane_theme().tokens;
    div()
        .id(id)
        .test_support()
        .h(px(26.0))
        .px(px(10.0))
        .rounded(tokens.radius_control)
        .bg(if active {
            tokens.bg_selected
        } else {
            tokens.bg_control
        })
        .border_1()
        .border_color(if active {
            tokens.accent_default
        } else {
            tokens.line_hairline
        })
        .flex()
        .items_center()
        .text_size(px(12.0))
        .text_color(if active {
            tokens.text_primary
        } else {
            tokens.text_secondary
        })
        .cursor_pointer()
        .on_click(on_click)
        .child(label)
}
