use gpui_kit::{AnyElement, Context, IntoElement, ParentElement, Styled, div, px};

use crate::components::{PaneButton, SectionCard};
use crate::state::AppState;
use crate::theme::PodpaneThemeExt;

use super::setting_toggle_row;

pub fn render_safety_ssh(state: &AppState, cx: &mut Context<crate::shell::AppRoot>) -> AnyElement {
    let tokens = cx.podpane_theme().tokens.clone();
    let safety = &state.settings.safety;

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(14.0))
        .child(
            SectionCard::new("Remote Safe Mode Latch")
                .child(setting_toggle_row(
                    "safety-toggle-remote-default",
                    "Enable Safe Mode by default on remote SSH hosts",
                    "Blocks Stop, Remove, and Prune until you click Unlock in the header.",
                    safety.remote_safe_mode_default,
                    cx.listener(|this, _, _, cx| {
                        this.state.update(cx, |s, _| {
                            s.settings.safety.remote_safe_mode_default =
                                !s.settings.safety.remote_safe_mode_default;
                            s.persist_settings();
                        });
                        cx.notify();
                    }),
                    cx,
                ))
                .child(setting_toggle_row(
                    "safety-toggle-host-switch",
                    "Lock when switching away from host",
                    "Automatically re-engages Safe Mode when changing the active host.",
                    safety.lock_on_host_switch,
                    cx.listener(|this, _, _, cx| {
                        this.state.update(cx, |s, _| {
                            s.settings.safety.lock_on_host_switch =
                                !s.settings.safety.lock_on_host_switch;
                            s.persist_settings();
                        });
                        cx.notify();
                    }),
                    cx,
                )),
        )
        .child(
            SectionCard::new("SSH Transport & Socket Forwarding")
                .child(setting_toggle_row(
                    "safety-toggle-mux",
                    "SSH Connection Multiplexing",
                    "Share a single persistent russh session for API socket, PTY, and SFTP.",
                    safety.ssh_multiplexing,
                    cx.listener(|this, _, _, cx| {
                        this.state.update(cx, |s, _| {
                            s.settings.safety.ssh_multiplexing =
                                !s.settings.safety.ssh_multiplexing;
                            s.persist_settings();
                        });
                        cx.notify();
                    }),
                    cx,
                ))
                .child(setting_toggle_row(
                    "safety-toggle-ssh-config",
                    "Auto-import ~/.ssh/config hosts",
                    "Discover Host aliases, ProxyJump hops, and IdentityFile paths on startup.",
                    safety.auto_import_ssh_config,
                    cx.listener(|this, _, _, cx| {
                        this.state.update(cx, |s, _| {
                            s.settings.safety.auto_import_ssh_config =
                                !s.settings.safety.auto_import_ssh_config;
                            s.persist_settings();
                        });
                        cx.notify();
                    }),
                    cx,
                ))
                .child(setting_toggle_row(
                    "safety-toggle-strict-hostkey",
                    "StrictHostKeyChecking (Verify SHA256 fingerprint)",
                    "Reject unknown or changed host keys automatically unless explicitly trusted.",
                    safety.strict_host_key_checking,
                    cx.listener(|this, _, _, cx| {
                        this.state.update(cx, |s, _| {
                            s.settings.safety.strict_host_key_checking =
                                !s.settings.safety.strict_host_key_checking;
                            s.persist_settings();
                        });
                        cx.notify();
                    }),
                    cx,
                ))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .pt(px(4.0))
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(tokens.text_secondary)
                                .child(format!(
                                    "Keepalive: {}s · Connect Timeout: {}s",
                                    safety.ssh_keepalive_secs, safety.ssh_connect_timeout_secs
                                )),
                        )
                        .child(
                            div()
                                .flex()
                                .gap(px(6.0))
                                .child(
                                    PaneButton::new("ssh-keepalive-cycle", "Cycle Keepalive")
                                        .ghost()
                                        .compact_height()
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.state.update(cx, |s, _| {
                                                s.settings.safety.ssh_keepalive_secs =
                                                    match s.settings.safety.ssh_keepalive_secs {
                                                        15 => 30,
                                                        30 => 60,
                                                        _ => 15,
                                                    };
                                                s.persist_settings();
                                            });
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    PaneButton::new("ssh-timeout-cycle", "Cycle Timeout")
                                        .ghost()
                                        .compact_height()
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.state.update(cx, |s, _| {
                                                s.settings.safety.ssh_connect_timeout_secs = match s
                                                    .settings
                                                    .safety
                                                    .ssh_connect_timeout_secs
                                                {
                                                    10 => 20,
                                                    20 => 30,
                                                    _ => 10,
                                                };
                                                s.persist_settings();
                                            });
                                            cx.notify();
                                        })),
                                ),
                        ),
                ),
        )
        .into_any_element()
}
