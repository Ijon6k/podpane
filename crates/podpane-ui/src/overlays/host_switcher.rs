use gpui_kit::assets::IconName;
use gpui_kit::component::input::Input;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, TestSupportExt, div, px,
};
use podpane_core::model::{HostProfile, HostStatus, HostTransport};

use crate::components::{IconButton, PaneButton, StatusDot, StatusTone};
use crate::icons::lucide_icon;
use crate::overlays::OverlayInputs;
use crate::state::{ActiveOverlay, AppState};
use crate::theme::PodpaneThemeExt;

use super::overlay_card_shell;

pub fn render_host_switcher(
    state: &AppState,
    inputs: &OverlayInputs,
    cx: &mut Context<crate::shell::AppRoot>,
) -> AnyElement {
    let tokens = cx.podpane_theme().tokens.clone();
    let local_group_title = if cfg!(target_os = "macos") {
        "Local & Machines"
    } else {
        "Local & WSL2"
    };

    let local_hosts: Vec<&HostProfile> =
        state.hosts.iter().filter(|h| !h.is_remote_ssh()).collect();
    let remote_hosts: Vec<&HostProfile> =
        state.hosts.iter().filter(|h| h.is_remote_ssh()).collect();

    div()
        .absolute()
        .inset_0()
        .pt(px(94.0))
        .pl(px(14.0))
        .flex()
        .items_start()
        .justify_start()
        .child(
            overlay_card_shell(cx, px(424.0))
                .id("host-switcher-popover")
                .on_click(|_, _, cx| cx.stop_propagation())
                .child(
                    div()
                        .p(px(10.0))
                        .flex()
                        .flex_col()
                        .gap(px(10.0))
                        .child(render_host_group(
                            local_group_title,
                            &local_hosts,
                            state,
                            inputs,
                            cx,
                        ))
                        .when(!remote_hosts.is_empty(), |this| {
                            this.child(render_host_group(
                                "Remote SSH",
                                &remote_hosts,
                                state,
                                inputs,
                                cx,
                            ))
                        })
                        .when(state.hosts.is_empty(), |this| {
                            this.child(
                                div()
                                    .py(px(16.0))
                                    .px(px(8.0))
                                    .text_size(px(12.0))
                                    .text_color(tokens.text_muted)
                                    .child("No local Docker, Podman, or WSL2 engines detected."),
                            )
                        }),
                )
                .child(
                    div()
                        .px(px(10.0))
                        .py(px(8.0))
                        .border_t_1()
                        .border_color(tokens.line_hairline)
                        .flex()
                        .justify_between()
                        .items_center()
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(tokens.text_muted)
                                .child("Agentless sockets & SSH"),
                        )
                        .child(
                            PaneButton::new("host-switcher-connect-btn", "Connect Host")
                                .secondary()
                                .compact_height()
                                .icon(IconName::Plus)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.state.update(cx, |s, _| {
                                        s.active_overlay = ActiveOverlay::ConnectHost;
                                    });
                                    cx.notify();
                                })),
                        ),
                ),
        )
        .into_any_element()
}

fn render_host_group(
    title: &str,
    hosts: &[&HostProfile],
    state: &AppState,
    inputs: &OverlayInputs,
    cx: &mut Context<crate::shell::AppRoot>,
) -> AnyElement {
    let tokens = cx.podpane_theme().tokens.clone();
    if hosts.is_empty() {
        return div().into_any_element();
    }
    let active_id = state.active_host_id.as_ref();
    let rename_input = inputs.host_rename_input.clone();

    div()
        .flex()
        .flex_col()
        .gap(px(4.0))
        .child(
            div()
                .px(px(6.0))
                .text_size(px(11.0))
                .font_weight(gpui_kit::FontWeight::MEDIUM)
                .text_color(tokens.text_muted)
                .child(title.to_string()),
        )
        .children(hosts.iter().map(|host| {
            let is_active = active_id == Some(&host.id);
            let menu_open = state.host_menu_open.as_ref() == Some(&host.id);
            let is_renaming = state.renaming_host_id.as_ref() == Some(&host.id);
            let host_id = host.id.clone();
            let host_id_menu = host.id.clone();
            let host_id_rename = host.id.clone();
            let host_id_refresh = host.id.clone();
            let host_id_delete = host.id.clone();
            let host_id_save = host.id.clone();
            let current_label = host.label.clone();
            let rename_input_for_open = rename_input.clone();
            let rename_input_for_view = rename_input.clone();
            let (tone, rtt_label) = match &host.status {
                HostStatus::Connected { rtt_ms } => (
                    StatusTone::Green,
                    rtt_ms.map_or_else(|| "Ready".to_string(), |ms| format!("{ms}ms")),
                ),
                HostStatus::Reconnecting { .. } => (StatusTone::Amber, "Reconnecting".to_string()),
                HostStatus::SocketInactive => (StatusTone::Amber, "Socket inactive".to_string()),
                HostStatus::Stopped => (StatusTone::Muted, "Stopped".to_string()),
                HostStatus::Error(_) => (StatusTone::Rose, "Error".to_string()),
            };
            let runtime_suffix = match host.runtime {
                podpane_core::model::RuntimeKind::PodmanRootless => " · Rootless Podman",
                podpane_core::model::RuntimeKind::PodmanRootful => " · Podman",
                podpane_core::model::RuntimeKind::Docker => "",
            };
            let endpoint_sub = match &host.transport {
                HostTransport::LocalUnixSocket { path } => {
                    format!("{}{runtime_suffix}", path.display())
                }
                HostTransport::WindowsNamedPipe { pipe_name } => {
                    format!("{pipe_name}{runtime_suffix}")
                }
                HostTransport::WslDistro { distro_name, .. } => {
                    format!("WSL2 · {distro_name}{runtime_suffix}")
                }
                HostTransport::RemoteSsh {
                    user,
                    hostname,
                    port,
                    ..
                } => format!("{user}@{hostname}:{port}{runtime_suffix}"),
            };

            let wsl_action = match (&host.transport, &host.status) {
                (HostTransport::WslDistro { distro_name, .. }, HostStatus::Stopped) => {
                    Some((distro_name.clone(), true))
                }
                (HostTransport::WslDistro { distro_name, .. }, _) => {
                    Some((distro_name.clone(), false))
                }
                _ => None,
            };

            div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(
                    div()
                        .id(format!("host-row-{}", host.id.as_str()))
                        .test_support()
                        .px(px(8.0))
                        .py(px(7.0))
                        .rounded(tokens.radius_control)
                        .bg(if is_active {
                            tokens.bg_selected
                        } else {
                            gpui_kit::transparent_black()
                        })
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .cursor_pointer()
                        .hover(|s| s.bg(tokens.bg_hover))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.state.update(cx, |s, _| {
                                s.host_menu_open = None;
                                s.renaming_host_id = None;
                                s.select_host(host_id.clone());
                            });
                            this.trigger_host_refresh(cx);
                        }))
                        .child(StatusDot::new(tone))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .child(
                                    div()
                                        .text_size(px(13.0))
                                        .font_weight(gpui_kit::FontWeight::MEDIUM)
                                        .text_color(tokens.text_primary)
                                        .truncate()
                                        .child(host.label.clone()),
                                )
                                .child(
                                    div()
                                        .font_family("JetBrainsMono Nerd Font")
                                        .text_size(px(11.0))
                                        .text_color(tokens.text_muted)
                                        .truncate()
                                        .child(endpoint_sub),
                                ),
                        )
                        .child(
                            div()
                                .font_family("JetBrainsMono Nerd Font")
                                .text_size(px(11.0))
                                .text_color(tokens.text_muted)
                                .child(rtt_label),
                        )
                        .when_some(wsl_action, |this, (distro, is_stopped)| {
                            let action_label = if is_stopped { "Start" } else { "Stop" };
                            let distro_for_click = distro.clone();
                            this.child(
                                div()
                                    .id(format!("wsl-toggle-{distro}"))
                                    .test_support()
                                    .px(px(6.0))
                                    .py(px(2.0))
                                    .rounded(tokens.radius_kbd)
                                    .bg(tokens.bg_control)
                                    .border_1()
                                    .border_color(tokens.line_hairline)
                                    .text_size(px(11.0))
                                    .text_color(tokens.text_secondary)
                                    .cursor_pointer()
                                    .hover(|s| s.bg(tokens.bg_hover))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        cx.stop_propagation();
                                        this.trigger_wsl_toggle(
                                            distro_for_click.clone(),
                                            is_stopped,
                                            cx,
                                        );
                                    }))
                                    .child(action_label),
                            )
                        })
                        .when(is_active, |this| {
                            this.child(lucide_icon(IconName::Check, px(13.0), tokens.accent_fg))
                        })
                        .child(
                            IconButton::new(
                                format!("host-menu-{}", host.id.as_str()),
                                IconName::EllipsisVertical,
                            )
                            .active(menu_open)
                            .on_click(cx.listener(
                                move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.state.update(cx, |s, _| {
                                        if s.host_menu_open.as_ref() == Some(&host_id_menu) {
                                            s.host_menu_open = None;
                                            s.renaming_host_id = None;
                                        } else {
                                            s.host_menu_open = Some(host_id_menu.clone());
                                            if s.renaming_host_id.as_ref() != Some(&host_id_menu) {
                                                s.renaming_host_id = None;
                                            }
                                        }
                                    });
                                    cx.notify();
                                },
                            )),
                        ),
                )
                .when(menu_open && !is_renaming, |col| {
                    col.child(
                        div()
                            .id(format!("host-actions-{}", host.id.as_str()))
                            .px(px(8.0))
                            .py(px(6.0))
                            .rounded(tokens.radius_control)
                            .bg(tokens.bg_inset)
                            .border_1()
                            .border_color(tokens.line_hairline)
                            .flex()
                            .items_center()
                            .justify_end()
                            .gap(px(6.0))
                            .child(
                                PaneButton::new(
                                    format!("host-rename-btn-{}", host.id.as_str()),
                                    "Rename",
                                )
                                .secondary()
                                .compact_height()
                                .icon(IconName::Pencil)
                                .on_click(cx.listener(
                                    move |this, _, window, cx| {
                                        let initial = current_label.clone();
                                        this.state.update(cx, |s, _| {
                                            s.renaming_host_id = Some(host_id_rename.clone());
                                        });
                                        rename_input_for_open.update(cx, |i, cx| {
                                            i.set_value(initial, window, cx);
                                            i.focus(window, cx);
                                        });
                                        cx.notify();
                                    },
                                )),
                            )
                            .child(
                                PaneButton::new(
                                    format!("host-refresh-btn-{}", host.id.as_str()),
                                    "Refresh",
                                )
                                .secondary()
                                .compact_height()
                                .icon(IconName::RefreshCw)
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        this.state.update(cx, |s, _| {
                                            s.host_menu_open = None;
                                            s.renaming_host_id = None;
                                            s.select_host(host_id_refresh.clone());
                                        });
                                        this.trigger_host_refresh(cx);
                                    },
                                )),
                            )
                            .child(
                                PaneButton::new(
                                    format!("host-delete-btn-{}", host.id.as_str()),
                                    "Delete",
                                )
                                .secondary()
                                .compact_height()
                                .icon(IconName::Trash)
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        this.state.update(cx, |s, _| {
                                            s.remove_host(&host_id_delete);
                                        });
                                        cx.notify();
                                    },
                                )),
                            ),
                    )
                })
                .when(is_renaming, |col| {
                    col.child(
                        div()
                            .id(format!("host-rename-bar-{}", host.id.as_str()))
                            .p(px(8.0))
                            .rounded(tokens.radius_control)
                            .bg(tokens.bg_inset)
                            .border_1()
                            .border_color(tokens.line_strong)
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .child(Input::new(&rename_input_for_view)),
                            )
                            .child(
                                PaneButton::new(
                                    format!("host-rename-save-{}", host.id.as_str()),
                                    "Save",
                                )
                                .primary()
                                .compact_height()
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        let next_label = this
                                            .host_rename_input
                                            .read(cx)
                                            .value()
                                            .trim()
                                            .to_string();
                                        this.state.update(cx, |s, _| {
                                            if !next_label.is_empty() {
                                                s.rename_host(&host_id_save, next_label);
                                            }
                                            s.renaming_host_id = None;
                                            s.host_menu_open = None;
                                        });
                                        cx.notify();
                                    },
                                )),
                            )
                            .child(
                                PaneButton::new(
                                    format!("host-rename-cancel-{}", host.id.as_str()),
                                    "Cancel",
                                )
                                .secondary()
                                .compact_height()
                                .on_click(cx.listener(
                                    |this, _, _, cx| {
                                        this.state.update(cx, |s, _| {
                                            s.renaming_host_id = None;
                                        });
                                        cx.notify();
                                    },
                                )),
                            ),
                    )
                })
        }))
        .into_any_element()
}
