use gpui_kit::assets::IconName;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, px,
};
use podpane_core::model::{HostProfile, HostStatus, HostTransport};

use crate::components::{PaneButton, StatusDot, StatusTone};
use crate::icons::lucide_icon;
use crate::state::{ActiveOverlay, AppState};
use crate::theme::PodpaneThemeExt;

use super::overlay_card_shell;

pub fn render_host_switcher(
    state: &AppState,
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
            overlay_card_shell(cx, px(396.0))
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
                            state.active_host_id.as_ref(),
                            cx,
                        ))
                        .when(!remote_hosts.is_empty(), |this| {
                            this.child(render_host_group(
                                "Remote SSH",
                                &remote_hosts,
                                state.active_host_id.as_ref(),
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
    active_id: Option<&podpane_core::model::HostId>,
    cx: &mut Context<crate::shell::AppRoot>,
) -> AnyElement {
    let tokens = cx.podpane_theme().tokens.clone();
    if hosts.is_empty() {
        return div().into_any_element();
    }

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
            let host_id = host.id.clone();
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
            let endpoint_sub = match &host.transport {
                HostTransport::LocalUnixSocket { path } => path.display().to_string(),
                HostTransport::WindowsNamedPipe { pipe_name } => pipe_name.clone(),
                HostTransport::WslDistro { distro_name, .. } => format!("WSL2 · {distro_name}"),
                HostTransport::RemoteSsh {
                    user,
                    hostname,
                    port,
                    ..
                } => format!("{user}@{hostname}:{port}"),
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
                .id(format!("host-row-{}", host.id.as_str()))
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
                .hover(|s| s.bg(tokens.bg_hover))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.state.update(cx, |s, _| s.select_host(host_id.clone()));
                    cx.notify();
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
                                .font_family("JetBrains Mono")
                                .text_size(px(11.0))
                                .text_color(tokens.text_muted)
                                .truncate()
                                .child(endpoint_sub),
                        ),
                )
                .child(
                    div()
                        .font_family("JetBrains Mono")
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
                            .px(px(6.0))
                            .py(px(2.0))
                            .rounded(tokens.radius_kbd)
                            .bg(tokens.bg_control)
                            .border_1()
                            .border_color(tokens.line_hairline)
                            .text_size(px(11.0))
                            .text_color(tokens.text_secondary)
                            .hover(|s| s.bg(tokens.bg_hover))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.state.update(cx, |s, _| {
                                    if let Some(engine) = &s.engine {
                                        let res = if is_stopped {
                                            engine.start_wsl_distro(&distro_for_click)
                                        } else {
                                            engine.stop_wsl_distro(&distro_for_click)
                                        };
                                        if let Err(diag) = res {
                                            s.active_diagnostic = Some(*diag);
                                            s.active_overlay = ActiveOverlay::EngineError;
                                        }
                                    }
                                    let remote_hosts: Vec<_> = s
                                        .hosts
                                        .iter()
                                        .filter(|h| h.is_remote_ssh())
                                        .cloned()
                                        .collect();
                                    let mut refreshed =
                                        podpane_platform::discovery::discover_local_hosts();
                                    refreshed.extend(remote_hosts);
                                    s.hosts = refreshed;
                                    s.refresh_active_host();
                                });
                                cx.notify();
                            }))
                            .child(action_label),
                    )
                })
                .when(is_active, |this| {
                    this.child(lucide_icon(IconName::Check, px(13.0), tokens.accent_fg))
                })
        }))
        .into_any_element()
}
