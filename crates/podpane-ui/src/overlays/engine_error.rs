use gpui_kit::assets::IconName;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, ClipboardItem, Context, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, px,
};
use podpane_core::diagnostics::sanitize_text;

use crate::components::{IconButton, PaneButton};
use crate::icons::lucide_icon;
use crate::state::AppState;
use crate::theme::PodpaneThemeExt;

use super::overlay_card_shell;

pub fn render_engine_error_modal(
    state: &AppState,
    cx: &mut Context<crate::shell::AppRoot>,
) -> AnyElement {
    let tokens = cx.podpane_theme().tokens.clone();
    let diag = state.active_diagnostic.clone().unwrap_or_else(|| {
        podpane_core::model::DiagnosticError::new(
            "ENGINE_CONNECTION_FAILED",
            "Engine socket unavailable",
            state
                .active_host()
                .map_or_else(|| "local", |h| h.label.as_str()),
            "local socket",
            "No diagnostic error payload attached.",
        )
    });

    let sanitized_raw = sanitize_text(&diag.raw_message);
    let full_error = format!(
        "[{}] {}\nHost: {}\nEndpoint: {}\nDetail: {}",
        diag.code, diag.title, diag.host_label, diag.endpoint, sanitized_raw
    );
    let suggested_fix = diag.suggested_fix.clone();
    let copy_fix_text = suggested_fix.clone().unwrap_or_default();

    div()
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .child(
            overlay_card_shell(cx, px(540.0))
                .id("engine-error-modal")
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
                                .flex()
                                .items_center()
                                .gap(px(10.0))
                                .child(
                                    div()
                                        .size(px(28.0))
                                        .rounded(px(7.0))
                                        .bg(tokens.status_rose_soft)
                                        .border_1()
                                        .border_color(tokens.status_rose)
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .child(lucide_icon(
                                            IconName::CircleAlert,
                                            px(15.0),
                                            tokens.status_rose,
                                        )),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .child(
                                            div()
                                                .text_size(px(15.0))
                                                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                                .text_color(tokens.text_primary)
                                                .child(diag.title),
                                        )
                                        .child(
                                            div()
                                                .font_family("JetBrainsMono Nerd Font")
                                                .text_size(px(11.0))
                                                .text_color(tokens.text_muted)
                                                .child(format!(
                                                    "{} · {}",
                                                    diag.host_label, diag.code
                                                )),
                                        ),
                                ),
                        )
                        .child(IconButton::new("close-engine-error", IconName::X).on_click(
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
                        .gap(px(12.0))
                        .child(
                            div()
                                .p(px(10.0))
                                .rounded(tokens.radius_control)
                                .bg(tokens.bg_inset)
                                .border_1()
                                .border_color(tokens.line_hairline)
                                .flex()
                                .flex_col()
                                .gap(px(4.0))
                                .child(
                                    div()
                                        .font_family("JetBrainsMono Nerd Font")
                                        .text_size(px(11.0))
                                        .text_color(tokens.text_muted)
                                        .child(format!("Endpoint: {}", diag.endpoint)),
                                )
                                .child(
                                    div()
                                        .font_family("JetBrainsMono Nerd Font")
                                        .text_size(px(12.0))
                                        .text_color(tokens.text_secondary)
                                        .child(sanitized_raw),
                                ),
                        )
                        .when_some(suggested_fix, |body, fix_cmd| {
                            body.child(
                                div()
                                    .p(px(10.0))
                                    .rounded(tokens.radius_control)
                                    .bg(tokens.status_amber_soft)
                                    .border_1()
                                    .border_color(tokens.status_amber_line)
                                    .flex()
                                    .flex_col()
                                    .gap(px(6.0))
                                    .child(
                                        div()
                                            .text_size(px(11.0))
                                            .font_weight(gpui_kit::FontWeight::MEDIUM)
                                            .text_color(tokens.text_primary)
                                            .child("Suggested Fix"),
                                    )
                                    .child(
                                        div()
                                            .font_family("JetBrainsMono Nerd Font")
                                            .text_size(px(12.0))
                                            .text_color(tokens.status_amber)
                                            .child(fix_cmd),
                                    ),
                            )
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
                        .justify_between()
                        .gap(px(8.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .when(!copy_fix_text.is_empty(), |row| {
                                    let fix_val = copy_fix_text.clone();
                                    row.child(
                                        PaneButton::new("modal-copy-fix", "Copy Fix")
                                            .secondary()
                                            .compact_height()
                                            .icon(IconName::Copy)
                                            .on_click(move |_, _, cx| {
                                                cx.write_to_clipboard(ClipboardItem::new_string(
                                                    fix_val.clone(),
                                                ));
                                            }),
                                    )
                                })
                                .child(
                                    PaneButton::new("modal-copy-error", "Copy Error")
                                        .secondary()
                                        .compact_height()
                                        .on_click(move |_, _, cx| {
                                            cx.write_to_clipboard(ClipboardItem::new_string(
                                                full_error.clone(),
                                            ));
                                        }),
                                ),
                        )
                        .child(
                            PaneButton::new("modal-retry-conn", "Retry Connection")
                                .primary()
                                .compact_height()
                                .icon(IconName::RotateCw)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.state.update(cx, |s, _| {
                                        s.close_overlay();
                                        s.refresh_active_host();
                                    });
                                    cx.notify();
                                })),
                        ),
                ),
        )
        .into_any_element()
}
