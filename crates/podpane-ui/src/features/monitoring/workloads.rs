use gpui_kit::assets::IconName;
use gpui_kit::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, TestSupportExt as _, div, px,
};
use podpane_core::model::ContainerState;

use crate::components::{
    BadgeTone, EmptyState, MetricCard, MetricVisual, SectionCard, StatusBadge,
};
use crate::overlays::dry_run_prune::format_bytes;
use crate::state::{AppState, MetricsWindow};
use crate::theme::PodpaneThemeExt;

pub fn render_workloads(state: &AppState, cx: &mut Context<crate::shell::AppRoot>) -> AnyElement {
    let tokens = cx.podpane_theme().tokens.clone();
    let mem_ratio = if state.telemetry.memory_total_bytes == 0 {
        0.0
    } else {
        (state.telemetry.memory_used_bytes as f64 / state.telemetry.memory_total_bytes as f64)
            as f32
    };
    let reclaimable: u64 = state
        .storage_breakdown
        .categories
        .iter()
        .map(|c| c.reclaimable_bytes)
        .sum();
    let net_rate = format!(
        "↓ {} /s · ↑ {} /s",
        format_bytes(state.telemetry.net_rx_bytes_per_sec),
        format_bytes(state.telemetry.net_tx_bytes_per_sec)
    );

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
                        .child("Host & Per-Container Resource Utilization"),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(4.0))
                        .child(window_pill("mon-win-5m", "5m", MetricsWindow::Min5, state.metrics_window == MetricsWindow::Min5, cx))
                        .child(window_pill("mon-win-15m", "15m", MetricsWindow::Min15, state.metrics_window == MetricsWindow::Min15, cx))
                        .child(window_pill("mon-win-1h", "1h", MetricsWindow::Hour1, state.metrics_window == MetricsWindow::Hour1, cx))
                        .child(window_pill("mon-win-24h", "24h", MetricsWindow::Hour24, state.metrics_window == MetricsWindow::Hour24, cx)),
                ),
        )
        .child(
            div()
                .grid()
                .grid_cols(4)
                .gap(px(10.0))
                .child(
                    MetricCard::new("Host CPU", format!("{:.1}%", state.telemetry.cpu_percent))
                        .visual(MetricVisual::SparkBars {
                            samples: state.cpu_history.clone(),
                            alert_threshold: 0.85,
                        }),
                )
                .child(
                    MetricCard::new(
                        "Memory",
                        format!(
                            "{} / {}",
                            format_bytes(state.telemetry.memory_used_bytes),
                            format_bytes(state.telemetry.memory_total_bytes)
                        ),
                    )
                    .visual(MetricVisual::Progress { ratio: mem_ratio }),
                )
                .child(MetricCard::new("Network I/O", net_rate))
                .child(
                    MetricCard::new("Reclaimable", format_bytes(reclaimable))
                        .value_color(tokens.status_amber),
                ),
        )
        .child(
            SectionCard::new("Per-Container CPU & Memory").child(if state.containers.is_empty() {
                EmptyState::new(
                    IconName::Activity,
                    "No Active Workloads",
                    "Connect a runtime host or start a container to stream live CPU and memory samples.",
                )
                .into_any_element()
            } else {
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .children(state.containers.iter().take(12).enumerate().map(|(i, c)| {
                        let running = matches!(c.state, ContainerState::Running);
                        div()
                            .id(("mon-workload", i))
                            .px(px(12.0))
                            .py(px(8.0))
                            .rounded(tokens.radius_control)
                            .bg(tokens.bg_inset)
                            .border_1()
                            .border_color(tokens.line_hairline)
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(
                                        div()
                                            .text_size(px(13.0))
                                            .font_weight(gpui_kit::FontWeight::MEDIUM)
                                            .text_color(tokens.text_primary)
                                            .child(c.name.clone()),
                                    )
                                    .child(StatusBadge::new(
                                        if running { "Running" } else { "Stopped" },
                                        if running {
                                            BadgeTone::Green
                                        } else {
                                            BadgeTone::Neutral
                                        },
                                    )),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(14.0))
                                    .text_size(px(12.0))
                                    .font_family("JetBrains Mono")
                                    .text_color(tokens.text_secondary)
                                    .child(format!("CPU {:.1}%", c.cpu_percent))
                                    .child(format!("MEM {}", format_bytes(c.memory_bytes))),
                            )
                    }))
                    .into_any_element()
            }),
        )
        .into_any_element()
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
