use gpui_kit::assets::IconName;
use gpui_kit::component::input::Input;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, TestSupportExt as _, div, px,
};
use podpane_core::model::HostTransport;

use crate::components::{IconButton, PaneButton};
use crate::icons::lucide_icon;
use crate::state::AppState;
use crate::theme::PodpaneThemeExt;

use super::{OverlayInputs, overlay_card_shell};

pub fn render_ssh_password_prompt(
    state: &AppState,
    inputs: &OverlayInputs,
    cx: &mut Context<crate::shell::AppRoot>,
) -> AnyElement {
    let tokens = cx.podpane_theme().tokens.clone();
    let host = state
        .ssh_password_prompt_host_id
        .as_ref()
        .and_then(|id| state.hosts.iter().find(|h| &h.id == id))
        .or_else(|| state.active_host());

    let (title, endpoint) = match host {
        Some(h) => match &h.transport {
            HostTransport::RemoteSsh {
                user,
                hostname,
                port,
                ..
            } => (h.label.clone(), format!("{user}@{hostname}:{port}")),
            _ => (h.label.clone(), String::new()),
        },
        None => ("SSH Host".to_string(), String::new()),
    };

    div()
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .child(
            overlay_card_shell(cx, px(440.0))
                .id("ssh-password-prompt-modal")
                .test_support()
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
                                .gap(px(8.0))
                                .child(lucide_icon(IconName::Lock, px(16.0), tokens.accent_fg))
                                .child(
                                    div()
                                        .text_size(px(15.0))
                                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                        .text_color(tokens.text_primary)
                                        .child(format!("Authenticate · {title}")),
                                ),
                        )
                        .child(IconButton::new("ssh-prompt-close", IconName::X).on_click(
                            cx.listener(|this, _, window, cx| {
                                this.clear_ssh_secret_inputs(window, cx);
                                this.state.update(cx, |s, _| {
                                    s.ssh_password_prompt_host_id = None;
                                    s.close_overlay();
                                });
                                cx.notify();
                            }),
                        )),
                )
                .child(
                    div()
                        .p(px(18.0))
                        .flex()
                        .flex_col()
                        .gap(px(12.0))
                        .when(!endpoint.is_empty(), |col| {
                            col.child(
                                div()
                                    .px(px(10.0))
                                    .py(px(8.0))
                                    .rounded(tokens.radius_control)
                                    .bg(tokens.bg_inset)
                                    .border_1()
                                    .border_color(tokens.line_hairline)
                                    .font_family("JetBrainsMono Nerd Font")
                                    .text_size(px(12.0))
                                    .text_color(tokens.text_secondary)
                                    .child(format!("ssh://{endpoint}")),
                            )
                        })
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(6.0))
                                .child(
                                    div()
                                        .text_size(px(12.0))
                                        .font_weight(gpui_kit::FontWeight::MEDIUM)
                                        .text_color(tokens.text_primary)
                                        .child("SSH Password"),
                                )
                                .child(Input::new(&inputs.ssh_password_input).mask_toggle()),
                        )
                        .child(
                            div()
                                .id("ssh-prompt-remember")
                                .test_support()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .cursor_pointer()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.state.update(cx, |s, _| {
                                        s.ssh_password_prompt_remember =
                                            !s.ssh_password_prompt_remember;
                                    });
                                    cx.notify();
                                }))
                                .child(
                                    div()
                                        .w(px(15.0))
                                        .h(px(15.0))
                                        .rounded(px(4.0))
                                        .bg(if state.ssh_password_prompt_remember {
                                            tokens.accent_default
                                        } else {
                                            tokens.bg_inset
                                        })
                                        .border_1()
                                        .border_color(if state.ssh_password_prompt_remember {
                                            tokens.accent_default
                                        } else {
                                            tokens.line_strong
                                        })
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .when(state.ssh_password_prompt_remember, |box_el| {
                                            box_el.child(lucide_icon(
                                                IconName::Check,
                                                px(11.0),
                                                tokens.text_on_accent,
                                            ))
                                        }),
                                )
                                .child(
                                    div()
                                        .text_size(px(12.0))
                                        .text_color(tokens.text_secondary)
                                        .child("Save password to OS Keychain"),
                                ),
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
                            PaneButton::new("ssh-prompt-cancel", "Cancel")
                                .secondary()
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.clear_ssh_secret_inputs(window, cx);
                                    this.state.update(cx, |s, _| {
                                        s.ssh_password_prompt_host_id = None;
                                        s.close_overlay();
                                    });
                                    cx.notify();
                                })),
                        )
                        .child(
                            PaneButton::new("ssh-prompt-connect", "Connect")
                                .primary()
                                .icon(IconName::ArrowRight)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.trigger_unlock_ssh_host(window, cx);
                                })),
                        ),
                ),
        )
        .into_any_element()
}
