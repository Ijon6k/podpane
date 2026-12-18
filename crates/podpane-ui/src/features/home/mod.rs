use gpui_kit::assets::IconName;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, ClipboardItem, Context, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, TestSupportExt as _, div, px,
};
use podpane_core::model::{HostStatus, HostTransport};

use crate::components::{
    BadgeTone, EmptyState, MetricCard, MetricVisual, PaneButton, SectionCard, StatusBadge,
    StatusDot, StatusTone,
};
use crate::icons::lucide_icon;
use crate::state::{ActiveOverlay, AppRoute, AppState};
use crate::theme::PodpaneThemeExt;

pub fn render_home(state: &AppState, cx: &mut Context<crate::shell::AppRoot>) -> AnyElement {
    let tokens = cx.podpane_theme().tokens.clone();

    if state.host_loading && state.containers.is_empty() {
        let host_label = state
            .active_host()
            .map_or_else(|| "host".to_string(), |h| h.label.clone());
        let subtitle = state.loading_message.clone().unwrap_or_else(|| {
            "Probing engine socket, systemd, and running workloads...".to_string()
        });
        return div()
            .flex_1()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .child(render_stats_row(state, cx))
            .child(EmptyState::new(
                IconName::Loader,
                format!("Connecting to {host_label}..."),
                subtitle,
            ))
            .into_any_element();
    }

    if let Some(host) = state.active_host()
        && matches!(
            host.status,
            HostStatus::SocketInactive | HostStatus::Stopped | HostStatus::Error(_)
        )
    {
        return render_socket_doctor_home(state, host, cx);
    }

    if state.stacks.is_empty() && state.container_count == 0 {
        return div()
            .flex_1()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .child(render_stats_row(state, cx))
            .child(
                EmptyState::new(
                    IconName::Box,
                    "No containers on this host",
                    "Deploy a Compose stack, pull an image, or connect another Docker, Podman, WSL2, or SSH host.",
                )
                .action(
                    PaneButton::new("empty-deploy-btn", "Deploy Stack")
                        .primary()
                        .icon(IconName::Rocket)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.state.update(cx, |s, _| s.navigate(AppRoute::Deploy));
                            cx.notify();
                        })),
                )
                .action(
                    PaneButton::new("empty-connect-btn", "Connect Host")
                        .secondary()
                        .icon(IconName::Server)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.state.update(cx, |s, _| {
                                s.active_overlay = ActiveOverlay::ConnectHost;
                            });
                            cx.notify();
                        })),
                ),
            )
            .into_any_element();
    }

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(14.0))
        .child(render_stats_row(state, cx))
        .child(
            div()
                .w_full()
                .flex()
                .items_start()
                .gap(px(14.0))
                .child(
                    div().flex_1().min_w_0().child(
                        SectionCard::new("Active Stacks")
                            .header_right(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(tokens.text_muted)
                                    .child(format!("{} groups", state.stacks.len())),
                            )
                            .children(state.stacks.iter().enumerate().map(|(idx, stack)| {
                                let tone = if stack.healthy {
                                    StatusTone::Green
                                } else {
                                    StatusTone::Amber
                                };
                                let stack_name_click = stack.name.clone();
                                let is_compose = stack.kind_badge == "Compose";
                                div()
                                    .id(("home-stack-row", idx))
                                    .test_support()
                                    .px(px(12.0))
                                    .py(px(10.0))
                                    .rounded(tokens.radius_control)
                                    .bg(tokens.bg_control)
                                    .border_1()
                                    .border_color(tokens.line_hairline)
                                    .cursor_pointer()
                                    .hover(|s| {
                                        s.border_color(tokens.line_strong).bg(tokens.bg_hover)
                                    })
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        if is_compose {
                                            this.open_compose_stack_by_name(
                                                &stack_name_click,
                                                window,
                                                cx,
                                            );
                                        } else {
                                            this.state.update(cx, |s, _| {
                                                s.container_stack_filter = None;
                                                s.navigate(AppRoute::Containers);
                                            });
                                            cx.notify();
                                        }
                                    }))
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap(px(12.0))
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .gap(px(3.0))
                                            .child(
                                                div()
                                                    .flex()
                                                    .items_center()
                                                    .gap(px(8.0))
                                                    .child(StatusDot::new(tone))
                                                    .child(
                                                        div()
                                                            .text_size(px(13.0))
                                                            .font_weight(
                                                                gpui_kit::FontWeight::MEDIUM,
                                                            )
                                                            .text_color(tokens.text_primary)
                                                            .child(stack.name.clone()),
                                                    )
                                                    .child(StatusBadge::new(
                                                        stack.kind_badge.clone(),
                                                        BadgeTone::Neutral,
                                                    )),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(12.0))
                                                    .text_color(tokens.text_muted)
                                                    .child(stack.status_summary.clone()),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .font_family("JetBrainsMono Nerd Font")
                                            .text_size(px(12.0))
                                            .text_color(tokens.text_secondary)
                                            .child(stack.cpu_text.clone()),
                                    )
                            })),
                    ),
                )
                .child(
                    div()
                        .w(px(360.0))
                        .flex_shrink_0()
                        .flex()
                        .flex_col()
                        .gap(px(14.0))
                        .child(
                            SectionCard::new("Needs Attention")
                                .header_right(
                                    div()
                                        .text_size(px(11.0))
                                        .text_color(tokens.text_muted)
                                        .child(format!("{} items", state.attention_items.len())),
                                )
                                .when(state.attention_items.is_empty(), |card| {
                                    card.child(
                                        div()
                                            .py(px(12.0))
                                            .text_size(px(12.0))
                                            .text_color(tokens.text_muted)
                                            .child("All workloads healthy"),
                                    )
                                })
                                .children(state.attention_items.iter().map(|item| {
                                    let target = item.target_route;
                                    let icon_color = if item.is_error {
                                        tokens.status_rose
                                    } else {
                                        tokens.status_amber
                                    };
                                    div()
                                        .px(px(10.0))
                                        .py(px(8.0))
                                        .rounded(tokens.radius_control)
                                        .bg(tokens.bg_control)
                                        .flex()
                                        .items_center()
                                        .gap(px(10.0))
                                        .child(lucide_icon(
                                            IconName::TriangleAlert,
                                            px(15.0),
                                            icon_color,
                                        ))
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .flex()
                                                .flex_col()
                                                .child(
                                                    div()
                                                        .text_size(px(12.0))
                                                        .font_weight(gpui_kit::FontWeight::MEDIUM)
                                                        .text_color(tokens.text_primary)
                                                        .truncate()
                                                        .child(item.title.clone()),
                                                )
                                                .child(
                                                    div()
                                                        .text_size(px(11.0))
                                                        .text_color(tokens.text_muted)
                                                        .truncate()
                                                        .child(item.detail.clone()),
                                                ),
                                        )
                                        .child(
                                            PaneButton::new(
                                                format!("attn-{}", item.id),
                                                item.action_label.clone(),
                                            )
                                            .secondary()
                                            .compact_height()
                                            .on_click(
                                                cx.listener(move |this, _, _, cx| {
                                                    this.state
                                                        .update(cx, |s, _| s.navigate(target));
                                                    cx.notify();
                                                }),
                                            ),
                                        )
                                })),
                        )
                        .child(
                            SectionCard::new("Quick Actions").child(
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .gap(px(8.0))
                                    .child(
                                        PaneButton::new("qa-deploy", "Deploy Stack")
                                            .primary()
                                            .compact_height()
                                            .icon(IconName::Rocket)
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.state.update(cx, |s, _| {
                                                    s.navigate(AppRoute::Deploy)
                                                });
                                                cx.notify();
                                            })),
                                    )
                                    .child(
                                        PaneButton::new("qa-pull", "Pull Image")
                                            .secondary()
                                            .compact_height()
                                            .icon(IconName::Layers)
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.state.update(cx, |s, _| {
                                                    s.navigate(AppRoute::Images)
                                                });
                                                cx.notify();
                                            })),
                                    )
                                    .child(
                                        PaneButton::new("qa-connect", "Connect Host")
                                            .secondary()
                                            .compact_height()
                                            .icon(IconName::Server)
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.state.update(cx, |s, _| {
                                                    s.active_overlay = ActiveOverlay::ConnectHost;
                                                });
                                                cx.notify();
                                            })),
                                    ),
                            ),
                        ),
                ),
        )
        .into_any_element()
}

fn render_stats_row(state: &AppState, cx: &Context<crate::shell::AppRoot>) -> impl IntoElement {
    let tokens = &cx.podpane_theme().tokens;
    let t = &state.telemetry;

    let is_connected = state
        .active_host()
        .is_some_and(|h| matches!(h.status, HostStatus::Connected { .. }));

    let mem_value = if t.memory_total_bytes > 0 {
        format!(
            "{:.1} / {:.1} GB",
            t.memory_used_bytes as f64 / 1e9,
            t.memory_total_bytes as f64 / 1e9
        )
    } else if is_connected && t.memory_used_bytes > 0 {
        format!("{:.1} GB", t.memory_used_bytes as f64 / 1e9)
    } else {
        "—".to_string()
    };
    let mem_ratio = if t.memory_total_bytes > 0 {
        (t.memory_used_bytes as f32 / t.memory_total_bytes as f32).clamp(0.0, 1.0)
    } else {
        0.0
    };

    let cpu_value = if state.active_host().is_some() && !state.cpu_history.is_empty() {
        format!("{:.1}%", t.cpu_percent)
    } else {
        "—".to_string()
    };
    let cpu_color = if t.cpu_percent >= 80.0 {
        tokens.status_amber
    } else {
        tokens.text_primary
    };

    let net_value = if is_connected || t.net_rx_bytes_per_sec > 0 || t.net_tx_bytes_per_sec > 0 {
        if t.net_rx_bytes_per_sec > 0
            && t.net_rx_bytes_per_sec < 100_000
            && t.net_tx_bytes_per_sec < 100_000
        {
            format!(
                "{:.1} / {:.1} KB/s",
                t.net_rx_bytes_per_sec as f64 / 1e3,
                t.net_tx_bytes_per_sec as f64 / 1e3
            )
        } else {
            format!(
                "{:.1} / {:.1} MB/s",
                t.net_rx_bytes_per_sec as f64 / 1e6,
                t.net_tx_bytes_per_sec as f64 / 1e6
            )
        }
    } else {
        "—".to_string()
    };

    let storage_value = if t.storage_total_bytes > 0 {
        format!(
            "{:.1} / {:.0} GB",
            t.storage_used_bytes as f64 / 1e9,
            t.storage_total_bytes as f64 / 1e9
        )
    } else if is_connected || t.storage_used_bytes > 0 {
        format!("{:.1} GB", t.storage_used_bytes as f64 / 1e9)
    } else {
        "—".to_string()
    };
    let storage_ratio = if t.storage_total_bytes > 0 {
        (t.storage_used_bytes as f32 / t.storage_total_bytes as f32).clamp(0.0, 1.0)
    } else {
        0.0
    };

    div()
        .w_full()
        .flex()
        .gap(px(12.0))
        .child(
            MetricCard::new("Memory", mem_value)
                .visual(MetricVisual::Progress { ratio: mem_ratio }),
        )
        .child(
            MetricCard::new("CPU", cpu_value)
                .value_color(cpu_color)
                .visual(MetricVisual::SparkBars {
                    samples: state.cpu_history.clone(),
                    alert_threshold: 0.80,
                }),
        )
        .child(MetricCard::new("Network", net_value))
        .child(
            MetricCard::new("Storage", storage_value).visual(MetricVisual::Progress {
                ratio: storage_ratio,
            }),
        )
}

fn render_socket_doctor_home(
    state: &AppState,
    host: &podpane_core::model::HostProfile,
    cx: &mut Context<crate::shell::AppRoot>,
) -> AnyElement {
    let tokens = cx.podpane_theme().tokens.clone();
    let host_label = host.label.clone();
    let (title, fix_cmd) = match (&host.transport, &host.status) {
        (HostTransport::WslDistro { .. }, HostStatus::Stopped) => (
            format!("WSL2 distro {host_label} is stopped"),
            format!("wsl.exe -d {host_label} -- true"),
        ),
        (_, HostStatus::Error(diag)) => (
            diag.title.clone(),
            diag.suggested_fix
                .clone()
                .unwrap_or_else(|| diag.endpoint.clone()),
        ),
        (HostTransport::WslDistro { .. }, HostStatus::SocketInactive) => (
            format!("Container socket is inactive in {host_label}"),
            "systemctl --user enable --now podman.socket".to_string(),
        ),
        _ => (
            format!("Socket inactive on {host_label}"),
            "systemctl --user enable --now podman.socket".to_string(),
        ),
    };
    let fix_for_copy = fix_cmd.clone();
    let can_enable_podman = matches!(
        &host.transport,
        HostTransport::WslDistro { .. } | HostTransport::LocalUnixSocket { .. }
    ) && fix_cmd.contains("podman.socket");

    div()
        .flex_1()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(14.0))
        .child(
            div()
                .w_full()
                .px(px(14.0))
                .py(px(10.0))
                .rounded(tokens.radius_card)
                .bg(tokens.status_amber_soft)
                .border_1()
                .border_color(tokens.status_amber_line)
                .flex()
                .items_center()
                .gap(px(12.0))
                .child(lucide_icon(
                    IconName::TriangleAlert,
                    px(16.0),
                    tokens.status_amber,
                ))
                .child(
                    div()
                        .text_size(px(13.0))
                        .font_weight(gpui_kit::FontWeight::MEDIUM)
                        .text_color(tokens.text_primary)
                        .child(title),
                )
                .child(div().flex_1())
                .when(can_enable_podman, |banner| {
                    banner.child(
                        PaneButton::new(
                            "doctor-enable-podman-btn",
                            if state.host_loading {
                                "Enabling..."
                            } else {
                                "Enable Podman Socket"
                            },
                        )
                        .primary()
                        .compact_height()
                        .icon(IconName::Play)
                        .disabled(state.host_loading)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.trigger_enable_podman_socket(cx);
                        })),
                    )
                })
                .child(
                    div()
                        .h(px(28.0))
                        .px(px(10.0))
                        .rounded(tokens.radius_control)
                        .bg(tokens.bg_inset)
                        .border_1()
                        .border_color(tokens.line_hairline)
                        .flex()
                        .items_center()
                        .font_family("JetBrainsMono Nerd Font")
                        .text_size(px(12.0))
                        .text_color(tokens.status_amber)
                        .child(fix_cmd),
                )
                .child(
                    PaneButton::new("doctor-copy-fix", "Copy Fix")
                        .secondary()
                        .compact_height()
                        .icon(IconName::Copy)
                        .on_click(move |_, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(fix_for_copy.clone()));
                        }),
                )
                .when(state.active_diagnostic.is_some(), |banner| {
                    banner.child(
                        PaneButton::new("doctor-view-details", "View Details")
                            .secondary()
                            .compact_height()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.state.update(cx, |s, _| {
                                    s.active_overlay = ActiveOverlay::EngineError;
                                });
                                cx.notify();
                            })),
                    )
                }),
        )
        .child(
            EmptyState::new(
                IconName::Wrench,
                format!("Waiting for engine socket on {host_label}"),
                if can_enable_podman {
                    "Click 'Enable Podman Socket' or run the command above in your terminal, then retry."
                } else {
                    "Run the suggested command in your distro or host terminal, then retry."
                },
            )
            .action(
                PaneButton::new("doctor-retry-btn", "Retry Connection")
                    .secondary()
                    .icon(IconName::RotateCw)
                    .disabled(state.host_loading)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.trigger_host_refresh(cx);
                    })),
            ),
        )
        .into_any_element()
}
