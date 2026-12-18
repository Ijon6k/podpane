use std::collections::BTreeMap;

use gpui_kit::assets::IconName;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, TestSupportExt as _, div, px,
};
use podpane_core::model::{ContainerState, ContainerSummary};

use crate::components::{BadgeTone, EmptyState, SectionCard, StatusBadge, StatusDot, StatusTone};
use crate::features::containers::format_bytes_compact;
use crate::icons::lucide_icon;
use crate::overlays::dry_run_prune::format_bytes;
use crate::state::{AppRoute, AppState, MetricsWindow};
use crate::theme::PodpaneThemeExt;

const MAX_MONITORING_ROWS: usize = 120;

pub fn render_workloads(state: &AppState, cx: &mut Context<crate::shell::AppRoot>) -> AnyElement {
    let tokens = cx.podpane_theme().tokens.clone();
    let mem_pct = if state.telemetry.memory_total_bytes == 0 {
        0.0
    } else {
        ((state.telemetry.memory_used_bytes as f64 / state.telemetry.memory_total_bytes as f64)
            * 100.0)
            .clamp(0.0, 100.0)
    };
    let cpu_peak = state.cpu_history.iter().copied().fold(0.0_f32, f32::max) * 100.0;
    let reclaimable: u64 = state
        .storage_breakdown
        .categories
        .iter()
        .map(|c| c.reclaimable_bytes)
        .sum();
    let net_rate = format!(
        "↓ {}/s · ↑ {}/s",
        format_bytes(state.telemetry.net_rx_bytes_per_sec),
        format_bytes(state.telemetry.net_tx_bytes_per_sec)
    );

    let anomaly_count = state
        .containers
        .iter()
        .filter(|c| is_anomaly_container(c))
        .count();

    let mut visible: Vec<&ContainerSummary> = state
        .containers
        .iter()
        .filter(|c| !state.monitoring_anomalies_only || is_anomaly_container(c))
        .collect();
    visible.sort_by(|a, b| {
        b.cpu_percent
            .total_cmp(&a.cpu_percent)
            .then_with(|| b.memory_bytes.cmp(&a.memory_bytes))
            .then_with(|| a.name.cmp(&b.name))
    });
    let total_visible = visible.len();
    let capped: Vec<&ContainerSummary> = visible.into_iter().take(MAX_MONITORING_ROWS).collect();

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
                        .text_size(px(12.0))
                        .text_color(tokens.text_muted)
                        .child("Host & Per-Container Resource Telemetry"),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(4.0))
                        .child(window_pill(
                            "mon-win-1m",
                            "1m",
                            MetricsWindow::Min1,
                            state.metrics_window == MetricsWindow::Min1,
                            cx,
                        ))
                        .child(window_pill(
                            "mon-win-5m",
                            "5m",
                            MetricsWindow::Min5,
                            state.metrics_window == MetricsWindow::Min5,
                            cx,
                        ))
                        .child(window_pill(
                            "mon-win-15m",
                            "15m",
                            MetricsWindow::Min15,
                            state.metrics_window == MetricsWindow::Min15,
                            cx,
                        ))
                        .child(window_pill(
                            "mon-win-1h",
                            "1h",
                            MetricsWindow::Hour1,
                            state.metrics_window == MetricsWindow::Hour1,
                            cx,
                        )),
                ),
        )
        .child(
            div()
                .grid()
                .grid_cols(2)
                .gap(px(12.0))
                .child(render_live_chart_card(
                    "CPU Usage",
                    format!("{:.1}%", state.telemetry.cpu_percent),
                    format!("Peak {:.1}%", cpu_peak.max(state.telemetry.cpu_percent as f32)),
                    &state.cpu_history,
                    true,
                    cx,
                ))
                .child(render_live_chart_card(
                    "Memory Usage",
                    format!(
                        "{} / {}",
                        format_bytes(state.telemetry.memory_used_bytes),
                        format_bytes(state.telemetry.memory_total_bytes)
                    ),
                    format!("{mem_pct:.0}% allocated"),
                    &state.memory_history,
                    false,
                    cx,
                )),
        )
        .child(
            div()
                .grid()
                .grid_cols(2)
                .gap(px(12.0))
                .child(
                    div()
                        .px(px(14.0))
                        .py(px(10.0))
                        .rounded(tokens.radius_card)
                        .bg(tokens.bg_elevated)
                        .border_1()
                        .border_color(tokens.line_hairline)
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(tokens.text_secondary)
                                .child("Host Network I/O"),
                        )
                        .child(
                            div()
                                .font_family("JetBrainsMono Nerd Font")
                                .text_size(px(12.0))
                                .font_weight(gpui_kit::FontWeight::MEDIUM)
                                .text_color(tokens.text_primary)
                                .child(net_rate),
                        ),
                )
                .child(
                    div()
                        .px(px(14.0))
                        .py(px(10.0))
                        .rounded(tokens.radius_card)
                        .bg(tokens.bg_elevated)
                        .border_1()
                        .border_color(tokens.line_hairline)
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(tokens.text_secondary)
                                .child("Reclaimable Storage"),
                        )
                        .child(
                            div()
                                .font_family("JetBrainsMono Nerd Font")
                                .text_size(px(12.0))
                                .font_weight(gpui_kit::FontWeight::MEDIUM)
                                .text_color(tokens.status_amber)
                                .child(format_bytes(reclaimable)),
                        ),
                ),
        )
        .child(
            SectionCard::new("Workload Utilization")
                .header_right(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(mode_pill(
                            "mon-mode-tree",
                            "Tree",
                            state.monitoring_tree_mode,
                            true,
                            cx,
                        ))
                        .child(mode_pill(
                            "mon-mode-flat",
                            &format!("Flat ({})", state.containers.len()),
                            !state.monitoring_tree_mode,
                            false,
                            cx,
                        ))
                        .child(
                            div()
                                .id("mon-filter-anomalies")
                                .test_support()
                                .h(px(26.0))
                                .px(px(10.0))
                                .rounded(tokens.radius_control)
                                .bg(if state.monitoring_anomalies_only {
                                    tokens.status_rose_soft
                                } else {
                                    tokens.bg_control
                                })
                                .border_1()
                                .border_color(if state.monitoring_anomalies_only {
                                    tokens.status_rose
                                } else {
                                    tokens.line_hairline
                                })
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .text_size(px(11.0))
                                .font_weight(gpui_kit::FontWeight::MEDIUM)
                                .text_color(if state.monitoring_anomalies_only {
                                    tokens.status_rose
                                } else {
                                    tokens.text_secondary
                                })
                                .cursor_pointer()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.state.update(cx, |s, _| {
                                        s.monitoring_anomalies_only = !s.monitoring_anomalies_only;
                                    });
                                    cx.notify();
                                }))
                                .child(format!("{anomaly_count} anomalies")),
                        ),
                )
                .child(if capped.is_empty() {
                    EmptyState::new(
                        IconName::Activity,
                        "No Matching Workloads",
                        "Connect a host or clear active anomaly filters to stream CPU, memory, net I/O, and PID telemetry.",
                    )
                    .into_any_element()
                } else if state.monitoring_tree_mode {
                    let mut grouped: BTreeMap<String, Vec<&ContainerSummary>> = BTreeMap::new();
                    for c in &capped {
                        let key = c
                            .stack
                            .clone()
                            .unwrap_or_else(|| "Standalone".to_string());
                        grouped.entry(key).or_default().push(c);
                    }
                    let standalone = grouped.remove("Standalone");
                    let ordered_groups = grouped
                        .into_iter()
                        .chain(standalone.into_iter().map(|st| ("Standalone".to_string(), st)));

                    div()
                        .w_full()
                        .rounded(tokens.radius_control)
                        .border_1()
                        .border_color(tokens.line_hairline)
                        .overflow_hidden()
                        .flex()
                        .flex_col()
                        .child(render_workload_header(cx))
                        .children(ordered_groups.flat_map(|(stack_name, items)| {
                            let mut rows = Vec::new();
                            let collapsed = state.collapsed_monitoring_stacks.contains(&stack_name);
                            let running = items
                                .iter()
                                .filter(|c| matches!(c.state, ContainerState::Running))
                                .count();
                            let total_cpu: f64 = items.iter().map(|c| c.cpu_percent).sum();
                            let total_mem: u64 = items.iter().map(|c| c.memory_bytes).sum();
                            let total_rx: u64 = items.iter().map(|c| c.net_rx_bytes).sum();
                            let total_tx: u64 = items.iter().map(|c| c.net_tx_bytes).sum();
                            let total_pids: u64 = items.iter().map(|c| c.pids).sum();
                            let stack_for_toggle = stack_name.clone();

                            rows.push(
                                div()
                                    .id(format!("mon-stack-{stack_name}"))
                                    .test_support()
                                    .h(px(36.0))
                                    .px(px(12.0))
                                    .bg(tokens.bg_inset)
                                    .border_t_1()
                                    .border_color(tokens.line_hairline)
                                    .flex()
                                    .items_center()
                                    .gap(px(10.0))
                                    .cursor_pointer()
                                    .hover(|s| s.bg(tokens.bg_hover))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.state.update(cx, |s, _| {
                                            s.toggle_monitoring_stack(&stack_for_toggle);
                                        });
                                        cx.notify();
                                    }))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w(px(180.0))
                                            .flex()
                                            .items_center()
                                            .gap(px(6.0))
                                            .child(lucide_icon(
                                                if collapsed {
                                                    IconName::ChevronRight
                                                } else {
                                                    IconName::ChevronDown
                                                },
                                                px(13.0),
                                                tokens.text_muted,
                                            ))
                                            .child(
                                                div()
                                                    .text_size(px(12.0))
                                                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                                    .text_color(tokens.text_primary)
                                                    .child(stack_name),
                                            )
                                            .child(StatusBadge::new(
                                                format!("{running}/{}", items.len()),
                                                if running == items.len() {
                                                    BadgeTone::Green
                                                } else if running > 0 {
                                                    BadgeTone::Amber
                                                } else {
                                                    BadgeTone::Neutral
                                                },
                                            )),
                                    )
                                    .child(div().w(px(90.0)))
                                    .child(div().w(px(68.0)))
                                    .child(
                                        div()
                                            .w(px(68.0))
                                            .font_family("JetBrainsMono Nerd Font")
                                            .text_size(px(11.0))
                                            .font_weight(gpui_kit::FontWeight::MEDIUM)
                                            .text_color(tokens.text_primary)
                                            .child(format!("{total_cpu:.1}%")),
                                    )
                                    .child(
                                        div()
                                            .w(px(82.0))
                                            .font_family("JetBrainsMono Nerd Font")
                                            .text_size(px(11.0))
                                            .font_weight(gpui_kit::FontWeight::MEDIUM)
                                            .text_color(tokens.text_primary)
                                            .child(format_bytes_compact(total_mem)),
                                    )
                                    .child(
                                        div()
                                            .w(px(128.0))
                                            .font_family("JetBrainsMono Nerd Font")
                                            .text_size(px(11.0))
                                            .text_color(tokens.text_muted)
                                            .child(format_net_pair(total_rx, total_tx)),
                                    )
                                    .child(
                                        div()
                                            .w(px(52.0))
                                            .font_family("JetBrainsMono Nerd Font")
                                            .text_size(px(11.0))
                                            .text_color(tokens.text_muted)
                                            .child(total_pids.to_string()),
                                    )
                                    .into_any_element(),
                            );

                            if !collapsed {
                                for c in items {
                                    rows.push(render_workload_row(c, state, true, cx));
                                }
                            }
                            rows
                        }))
                        .into_any_element()
                } else {
                    div()
                        .w_full()
                        .rounded(tokens.radius_control)
                        .border_1()
                        .border_color(tokens.line_hairline)
                        .overflow_hidden()
                        .flex()
                        .flex_col()
                        .child(render_workload_header(cx))
                        .children(
                            capped
                                .into_iter()
                                .map(|c| render_workload_row(c, state, false, cx)),
                        )
                        .when(total_visible > MAX_MONITORING_ROWS, |tbl| {
                            tbl.child(
                                div()
                                    .px(px(12.0))
                                    .py(px(6.0))
                                    .border_t_1()
                                    .border_color(tokens.line_hairline)
                                    .text_size(px(11.0))
                                    .text_color(tokens.text_muted)
                                    .child(format!(
                                        "Showing top {MAX_MONITORING_ROWS} of {total_visible} workloads."
                                    )),
                            )
                        })
                        .into_any_element()
                }),
        )
        .into_any_element()
}

fn render_live_chart_card(
    title: &'static str,
    primary_val: String,
    right_note: String,
    samples: &[f32],
    alert_colors: bool,
    cx: &gpui_kit::App,
) -> AnyElement {
    let tokens = &cx.podpane_theme().tokens;
    let padded: Vec<f32> = if samples.len() >= 16 {
        samples[samples.len() - 16..].to_vec()
    } else {
        let mut v = vec![0.04; 16 - samples.len()];
        v.extend_from_slice(samples);
        v
    };

    div()
        .p(px(14.0))
        .rounded(tokens.radius_card)
        .bg(tokens.bg_elevated)
        .border_1()
        .border_color(tokens.line_hairline)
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
                        .flex_col()
                        .gap(px(2.0))
                        .child(
                            div()
                                .text_size(px(12.0))
                                .font_weight(gpui_kit::FontWeight::MEDIUM)
                                .text_color(tokens.text_secondary)
                                .child(title),
                        )
                        .child(
                            div()
                                .font_family("JetBrainsMono Nerd Font")
                                .text_size(px(18.0))
                                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                .text_color(tokens.text_primary)
                                .child(primary_val),
                        ),
                )
                .child(
                    div()
                        .font_family("JetBrainsMono Nerd Font")
                        .text_size(px(11.0))
                        .text_color(tokens.text_muted)
                        .child(right_note),
                ),
        )
        .child(
            div()
                .h(px(64.0))
                .w_full()
                .px(px(6.0))
                .py(px(6.0))
                .rounded(tokens.radius_control)
                .bg(tokens.bg_inset)
                .flex()
                .items_end()
                .gap(px(4.0))
                .children(padded.into_iter().map(|s| {
                    let h_ratio = s.clamp(0.06, 1.0);
                    let bar_color = if alert_colors && s >= 0.85 {
                        tokens.status_amber
                    } else if alert_colors {
                        tokens.accent_default
                    } else {
                        tokens.chart_neutral
                    };
                    div()
                        .flex_1()
                        .h(px(52.0 * h_ratio))
                        .rounded(tokens.radius_bar)
                        .bg(bar_color)
                })),
        )
        .into_any_element()
}

fn render_workload_header(cx: &gpui_kit::App) -> AnyElement {
    let tokens = &cx.podpane_theme().tokens;
    div()
        .h(px(30.0))
        .px(px(12.0))
        .bg(tokens.bg_control)
        .flex()
        .items_center()
        .gap(px(10.0))
        .text_size(px(11.0))
        .font_weight(gpui_kit::FontWeight::MEDIUM)
        .text_color(tokens.text_muted)
        .child(div().flex_1().min_w(px(180.0)).child("Workload"))
        .child(div().w(px(90.0)).child("Status"))
        .child(div().w(px(68.0)).child("Trend"))
        .child(div().w(px(68.0)).child("CPU"))
        .child(div().w(px(82.0)).child("Memory"))
        .child(div().w(px(128.0)).child("Net I/O"))
        .child(div().w(px(52.0)).child("PIDs"))
        .into_any_element()
}

fn render_workload_row(
    c: &ContainerSummary,
    state: &AppState,
    indented: bool,
    cx: &mut Context<crate::shell::AppRoot>,
) -> AnyElement {
    let tokens = &cx.podpane_theme().tokens;
    let (tone, status_label, badge_tone) = workload_status(&c.state);
    let cid = c.id.clone();
    let samples = state
        .container_cpu_history
        .get(c.id.as_str())
        .cloned()
        .unwrap_or_else(|| vec![(c.cpu_percent as f32 / 100.0).clamp(0.0, 1.0)]);
    let mini: Vec<f32> = if samples.len() >= 8 {
        samples[samples.len() - 8..].to_vec()
    } else {
        let mut v = vec![0.08; 8 - samples.len()];
        v.extend_from_slice(&samples);
        v
    };

    div()
        .id(format!("mon-workload-{}", c.id.as_str()))
        .test_support()
        .h(px(36.0))
        .px(px(12.0))
        .border_t_1()
        .border_color(tokens.line_hairline)
        .flex()
        .items_center()
        .gap(px(10.0))
        .cursor_pointer()
        .hover(|s| s.bg(tokens.bg_hover))
        .on_click(cx.listener(move |this, _, _, cx| {
            this.state.update(cx, |s, _| {
                s.navigate(AppRoute::Containers);
            });
            this.trigger_container_inspect(cid.clone(), cx);
        }))
        .child(
            div()
                .flex_1()
                .min_w(px(180.0))
                .flex()
                .items_center()
                .gap(px(6.0))
                .when(indented, |w| {
                    w.pl(px(12.0)).child(
                        div()
                            .font_family("JetBrainsMono Nerd Font")
                            .text_size(px(11.0))
                            .text_color(tokens.text_muted)
                            .child("└─"),
                    )
                })
                .child(StatusDot::new(tone))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(px(12.0))
                        .font_weight(gpui_kit::FontWeight::MEDIUM)
                        .text_color(tokens.text_primary)
                        .truncate()
                        .child(c.name.clone()),
                ),
        )
        .child(
            div()
                .w(px(90.0))
                .child(StatusBadge::new(status_label, badge_tone)),
        )
        .child(
            div()
                .w(px(68.0))
                .h(px(18.0))
                .flex()
                .items_end()
                .gap(px(2.0))
                .children(mini.into_iter().map(|v| {
                    let h = v.clamp(0.12, 1.0);
                    let color = if v >= 0.8 {
                        tokens.status_amber
                    } else {
                        tokens.chart_neutral
                    };
                    div()
                        .flex_1()
                        .h(px(16.0 * h))
                        .rounded(tokens.radius_bar)
                        .bg(color)
                })),
        )
        .child(
            div()
                .w(px(68.0))
                .font_family("JetBrainsMono Nerd Font")
                .text_size(px(11.0))
                .text_color(tokens.text_secondary)
                .child(format!("{:.1}%", c.cpu_percent)),
        )
        .child(
            div()
                .w(px(82.0))
                .font_family("JetBrainsMono Nerd Font")
                .text_size(px(11.0))
                .text_color(tokens.text_secondary)
                .child(format_bytes_compact(c.memory_bytes)),
        )
        .child(
            div()
                .w(px(128.0))
                .font_family("JetBrainsMono Nerd Font")
                .text_size(px(11.0))
                .text_color(tokens.text_muted)
                .truncate()
                .child(format_net_pair(c.net_rx_bytes, c.net_tx_bytes)),
        )
        .child(
            div()
                .w(px(52.0))
                .font_family("JetBrainsMono Nerd Font")
                .text_size(px(11.0))
                .text_color(tokens.text_muted)
                .child(if c.pids > 0 {
                    c.pids.to_string()
                } else {
                    "—".to_string()
                }),
        )
        .into_any_element()
}

fn is_anomaly_container(c: &ContainerSummary) -> bool {
    match c.state {
        ContainerState::Restarting | ContainerState::Dead => true,
        ContainerState::Exited {
            exit_code,
            oom_killed,
        } => oom_killed || exit_code != 0,
        ContainerState::Running => c.cpu_percent >= 80.0,
        _ => false,
    }
}

fn workload_status(state: &ContainerState) -> (StatusTone, &'static str, BadgeTone) {
    match state {
        ContainerState::Running => (StatusTone::Green, "Running", BadgeTone::Green),
        ContainerState::Restarting => (StatusTone::Amber, "Restarting", BadgeTone::Amber),
        ContainerState::Paused => (StatusTone::Amber, "Paused", BadgeTone::Amber),
        ContainerState::Created => (StatusTone::Muted, "Created", BadgeTone::Neutral),
        ContainerState::Exited {
            oom_killed: true, ..
        } => (StatusTone::Rose, "OOMKilled", BadgeTone::Rose),
        ContainerState::Exited { exit_code, .. } if *exit_code != 0 => {
            (StatusTone::Rose, "Exited", BadgeTone::Rose)
        }
        ContainerState::Exited { .. } => (StatusTone::Muted, "Exited", BadgeTone::Neutral),
        ContainerState::Dead => (StatusTone::Rose, "Dead", BadgeTone::Rose),
    }
}

fn format_net_pair(rx: u64, tx: u64) -> String {
    if rx == 0 && tx == 0 {
        "—".to_string()
    } else {
        format!(
            "↓{} ↑{}",
            format_bytes_compact(rx),
            format_bytes_compact(tx)
        )
    }
}

fn mode_pill(
    id: &'static str,
    label: &str,
    active: bool,
    tree_mode: bool,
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
            tokens.line_strong
        } else {
            tokens.line_hairline
        })
        .flex()
        .items_center()
        .text_size(px(11.0))
        .font_weight(gpui_kit::FontWeight::MEDIUM)
        .text_color(if active {
            tokens.text_primary
        } else {
            tokens.text_secondary
        })
        .cursor_pointer()
        .on_click(cx.listener(move |this, _, _, cx| {
            this.state.update(cx, |s, _| {
                s.monitoring_tree_mode = tree_mode;
            });
            cx.notify();
        }))
        .child(label.to_string())
}

fn window_pill(
    id: &'static str,
    label: &'static str,
    window: MetricsWindow,
    active: bool,
    cx: &mut Context<crate::shell::AppRoot>,
) -> impl IntoElement {
    let tokens = &cx.podpane_theme().tokens;
    div()
        .id(id)
        .test_support()
        .h(px(24.0))
        .px(px(8.0))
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
        .text_size(px(11.0))
        .text_color(if active {
            tokens.text_primary
        } else {
            tokens.text_muted
        })
        .cursor_pointer()
        .on_click(cx.listener(move |this, _, _, cx| {
            this.state.update(cx, |s, _| s.metrics_window = window);
            cx.notify();
        }))
        .child(label)
}
