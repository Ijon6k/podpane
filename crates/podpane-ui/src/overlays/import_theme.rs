use gpui_kit::assets::IconName;
use gpui_kit::component::input::Input;
use gpui_kit::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, px,
};
use podpane_core::theme::PodpaneTheme;

use crate::components::{BadgeTone, IconButton, PaneButton, StatusBadge};
use crate::state::AppState;
use crate::theme::{PodpaneThemeExt, apply_theme};

use super::{OverlayInputs, overlay_card_shell};

pub fn render_import_theme_modal(
    state: &AppState,
    inputs: &OverlayInputs,
    cx: &mut Context<crate::shell::AppRoot>,
) -> AnyElement {
    let tokens = cx.podpane_theme().tokens.clone();
    let json_input = inputs.theme_json_input.clone();
    let is_valid = state.theme_import_validation.is_ok();

    div()
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .child(
            overlay_card_shell(cx, px(520.0))
                .id("import-theme-modal")
                .on_click(|_, _, cx| cx.stop_propagation())
                .child(
                    div()
                        .px(px(18.0))
                        .py(px(14.0))
                        .border_b_1()
                        .border_color(tokens.line_hairline)
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_size(px(15.0))
                                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                .text_color(tokens.text_primary)
                                .child("Import Podpane Theme JSON"),
                        )
                        .child(IconButton::new("close-import-theme", IconName::X).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.state.update(cx, |s, _| s.close_overlay());
                                cx.notify();
                            }),
                        )),
                )
                .child(
                    div()
                        .px(px(18.0))
                        .py(px(14.0))
                        .flex()
                        .flex_col()
                        .gap(px(10.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(6.0))
                                        .child(
                                            PaneButton::new(
                                                "import-theme-browse-btn",
                                                "Browse .json...",
                                            )
                                            .secondary()
                                            .compact_height()
                                            .icon(IconName::FolderOpen)
                                            .on_click(cx.listener(|_this, _, _, cx| {
                                                let rx = cx.prompt_for_paths(
                                                    gpui_kit::PathPromptOptions {
                                                        files: true,
                                                        directories: false,
                                                        multiple: false,
                                                        prompt: Some(
                                                            "Select Podpane Theme JSON".into(),
                                                        ),
                                                    },
                                                );
                                                cx.spawn(async move |this, cx| {
                                                    if let Ok(Ok(Some(paths))) = rx.await
                                                        && let Some(path) = paths.into_iter().next()
                                                    {
                                                        let _ = this.update(cx, |app_root, cx| {
                                                            match std::fs::read(&path) {
                                                                Ok(bytes) if bytes.len() <= 256 * 1024 => {
                                                                    let raw = String::from_utf8_lossy(&bytes).into_owned();
                                                                    app_root.state.update(cx, |s, _| {
                                                                        s.validate_theme_import_draft(&raw);
                                                                    });
                                                                }
                                                                Ok(_) => {
                                                                    app_root.state.update(cx, |s, _| {
                                                                        s.status_notice = Some("Theme JSON exceeds 256 KB limit".to_string());
                                                                    });
                                                                }
                                                                Err(err) => {
                                                                    app_root.state.update(cx, |s, _| {
                                                                        s.status_notice = Some(format!("Failed to read theme file: {err}"));
                                                                    });
                                                                }
                                                            }
                                                            cx.notify();
                                                        });
                                                    }
                                                })
                                                .detach();
                                            })),
                                        )
                                        .child(
                                            PaneButton::new(
                                                "import-theme-sample-valid",
                                                "Valid Preset",
                                            )
                                            .secondary()
                                            .compact_height()
                                            .on_click(
                                                cx.listener(|this, _, window, cx| {
                                                    let json =
                                                        PodpaneTheme::sample_valid_custom_json();
                                                    this.theme_json_input.update(
                                                        cx,
                                                        |input, cx| {
                                                            input.set_value(&json, window, cx);
                                                        },
                                                    );
                                                    this.state.update(cx, |s, _| {
                                                        s.validate_theme_import_draft(&json);
                                                    });
                                                    cx.notify();
                                                }),
                                            ),
                                        )
                                        .child(
                                            PaneButton::new(
                                                "import-theme-sample-invalid",
                                                "Test Invalid Noise",
                                            )
                                            .ghost()
                                            .compact_height()
                                            .on_click(
                                                cx.listener(|this, _, window, cx| {
                                                    let bad =
                                                        PodpaneTheme::sample_invalid_noise_json();
                                                    this.theme_json_input.update(
                                                        cx,
                                                        |input, cx| {
                                                            input.set_value(bad, window, cx);
                                                        },
                                                    );
                                                    this.state.update(cx, |s, _| {
                                                        s.validate_theme_import_draft(bad);
                                                    });
                                                    cx.notify();
                                                }),
                                            ),
                                        )
                                        .child(
                                            PaneButton::new(
                                                "import-theme-validate-btn",
                                                "Validate",
                                            )
                                            .ghost()
                                            .compact_height()
                                            .on_click(
                                                cx.listener(|this, _, _, cx| {
                                                    let raw = this
                                                        .theme_json_input
                                                        .read(cx)
                                                        .value()
                                                        .to_string();
                                                    this.state.update(cx, |s, _| {
                                                        s.validate_theme_import_draft(&raw);
                                                    });
                                                    cx.notify();
                                                }),
                                            ),
                                        ),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.0))
                                        .font_family("JetBrainsMono Nerd Font")
                                        .text_color(tokens.text_muted)
                                        .child("podpane-theme.json"),
                                ),
                        )
                        .child(Input::new(&json_input))
                        .child(
                            div()
                                .p(px(10.0))
                                .rounded(tokens.radius_control)
                                .bg(tokens.bg_inset)
                                .border_1()
                                .border_color(tokens.line_hairline)
                                .max_h(px(140.0))
                                .overflow_hidden()
                                .text_size(px(11.0))
                                .font_family("JetBrainsMono Nerd Font")
                                .text_color(tokens.text_secondary)
                                .child(state.theme_import_draft.clone()),
                        )
                        .child(match &state.theme_import_validation {
                            Ok(_) => StatusBadge::new(
                                "Valid Podpane Theme JSON · Semantic colors locked",
                                BadgeTone::Green,
                            ),
                            Err(err) => StatusBadge::new(err.clone(), BadgeTone::Rose),
                        }),
                )
                .child(
                    div()
                        .px(px(18.0))
                        .py(px(12.0))
                        .border_t_1()
                        .border_color(tokens.line_hairline)
                        .flex()
                        .items_center()
                        .justify_end()
                        .gap(px(8.0))
                        .child(
                            PaneButton::new("import-theme-cancel", "Cancel")
                                .secondary()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.state.update(cx, |s, _| s.close_overlay());
                                    cx.notify();
                                })),
                        )
                        .child(
                            PaneButton::new("import-theme-apply-btn", "Apply Theme")
                                .primary()
                                .disabled(!is_valid)
                                .icon(IconName::Check)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    let valid_theme =
                                        this.state.read(cx).theme_import_validation.clone();
                                    if let Ok(theme) = valid_theme {
                                        apply_theme(theme.clone(), Some(window), cx);
                                        this.state.update(cx, |s, _| {
                                            s.settings.theme = theme;
                                            s.persist_settings();
                                            s.close_overlay();
                                            s.status_notice =
                                                Some("Applied imported theme".to_string());
                                        });
                                        cx.notify();
                                    }
                                })),
                        ),
                ),
        )
        .into_any_element()
}
