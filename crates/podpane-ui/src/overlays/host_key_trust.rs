use gpui_kit::assets::IconName;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, px,
};

use crate::components::{IconButton, PaneButton};
use crate::icons::lucide_icon;
use crate::state::AppState;
use crate::theme::PodpaneThemeExt;

use super::overlay_card_shell;

pub fn render_host_key_trust_modal(
    state: &AppState,
    cx: &mut Context<crate::shell::AppRoot>,
) -> AnyElement {
    let tokens = cx.podpane_theme().tokens.clone();
    let Some(prompt) = state.pending_host_key.clone() else {
        return div().into_any_element();
    };

    let is_mismatch = prompt.is_mismatch;
    let title = if is_mismatch {
        "SSH Host Key Changed — Possible MITM"
    } else {
        "Verify SSH Host Authenticity"
    };
    let icon_color = if is_mismatch {
        tokens.status_rose
    } else {
        tokens.status_amber
    };
    let icon_bg = if is_mismatch {
        tokens.status_rose_soft
    } else {
        tokens.status_amber_soft
    };
    let icon_line = if is_mismatch {
        tokens.status_rose
    } else {
        tokens.status_amber_line
    };

    div()
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .child(
            overlay_card_shell(cx, px(520.0))
                .id("host-key-trust-modal")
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
                                        .bg(icon_bg)
                                        .border_1()
                                        .border_color(icon_line)
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .child(lucide_icon(IconName::ShieldAlert, px(15.0), icon_color)),
                                )
                                .child(
                                    div()
                                        .text_size(px(15.0))
                                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                        .text_color(tokens.text_primary)
                                        .child(title),
                                ),
                        )
                        .child(
                            IconButton::new("close-host-key-modal", IconName::X).on_click(
                                cx.listener(|this, _, _, cx| {
                                    this.state.update(cx, |s, _| {
                                        s.pending_host_key = None;
                                        s.close_overlay();
                                    });
                                    cx.notify();
                                }),
                            ),
                        ),
                )
                .child(
                    div()
                        .px(px(18.0))
                        .py(px(16.0))
                        .flex()
                        .flex_col()
                        .gap(px(10.0))
                        .child(
                            div()
                                .text_size(px(13.0))
                                .text_color(tokens.text_secondary)
                                .child(if is_mismatch {
                                    format!(
                                        "Remote host identification for {}:{} has changed at known_hosts line {}. Connection blocked to protect against tampering.",
                                        prompt.host,
                                        prompt.port,
                                        prompt.known_hosts_line.unwrap_or(1)
                                    )
                                } else {
                                    format!(
                                        "Host {}:{} is not in known_hosts. Confirm this {} fingerprint matches your server before trusting:",
                                        prompt.host, prompt.port, prompt.algorithm
                                    )
                                }),
                        )
                        .when_some(prompt.expected_fingerprint.clone(), |body, expected| {
                            body.child(
                                div()
                                    .p(px(10.0))
                                    .rounded(tokens.radius_control)
                                    .bg(tokens.bg_inset)
                                    .border_1()
                                    .border_color(tokens.line_hairline)
                                    .font_family("JetBrainsMono Nerd Font")
                                    .text_size(px(11.0))
                                    .text_color(tokens.text_muted)
                                    .child(format!("Expected: {expected}")),
                            )
                        })
                        .child(
                            div()
                                .p(px(10.0))
                                .rounded(tokens.radius_control)
                                .bg(tokens.bg_inset)
                                .border_1()
                                .border_color(tokens.line_hairline)
                                .font_family("JetBrainsMono Nerd Font")
                                .text_size(px(12.0))
                                .text_color(icon_color)
                                .child(format!("Received: {}", prompt.actual_fingerprint)),
                        ),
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
                            PaneButton::new(
                                "host-key-cancel",
                                if is_mismatch { "Close" } else { "Cancel" },
                            )
                            .secondary()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.state.update(cx, |s, _| {
                                    s.pending_host_key = None;
                                    s.close_overlay();
                                });
                                cx.notify();
                            })),
                        )
                        .when(!is_mismatch, |footer| {
                            footer.child(
                                PaneButton::new("host-key-trust-save", "Trust & Save")
                                    .primary()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.state.update(cx, |s, _| {
                                            if let (Some(engine), Some(p)) =
                                                (&s.engine, s.pending_host_key.as_ref())
                                            {
                                                if !p.key_blob_base64.is_empty() {
                                                    match engine.save_trusted_host_key(
                                                        &p.host,
                                                        p.port,
                                                        &p.algorithm,
                                                        &p.key_blob_base64,
                                                    ) {
                                                        Ok(path) => {
                                                            s.status_notice = Some(format!(
                                                                "Saved host key to {}",
                                                                path.display()
                                                            ));
                                                        }
                                                        Err(err) => {
                                                            s.status_notice = Some(err.to_string());
                                                        }
                                                    }
                                                }
                                            }
                                            s.pending_host_key = None;
                                            s.close_overlay();
                                        });
                                        cx.notify();
                                    })),
                            )
                        }),
                ),
        )
        .into_any_element()
}
