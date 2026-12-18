pub mod canvas;
pub mod detail_panel;
pub mod node_card;

use gpui_kit::assets::IconName;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, TestSupportExt as _, div, px,
};
use podpane_core::model::{HostStatus, RuntimeKind};
use podpane_engine::{TopologyMode, available_topology_modes, is_mode_supported};

use crate::components::{EmptyState, PaneButton, StatusDot, StatusTone};
use crate::state::AppState;
use crate::theme::PodpaneThemeExt;

use self::canvas::render_topology_canvas;
use self::detail_panel::render_topology_detail_panel;

pub fn render_topology(state: &AppState, cx: &mut Context<crate::shell::AppRoot>) -> AnyElement {
    let tokens = cx.podpane_theme().tokens.clone();
    let graph = state.topology_graph();
    let runtime = state
        .active_host()
        .map_or(RuntimeKind::Docker, |h| h.runtime);
    let modes = available_topology_modes(runtime);
    let active_mode = if is_mode_supported(state.topology_mode, runtime) {
        state.topology_mode
    } else {
        TopologyMode::Overview
    };

    let selected_node = state
        .selected_topology_node
        .as_deref()
        .and_then(|id| graph.node_by_id(id));

    let runtime_label = match runtime {
        RuntimeKind::Docker => "Docker Engine",
        RuntimeKind::PodmanRootless => "Podman Rootless",
        RuntimeKind::PodmanRootful => "Podman Rootful",
    };
    let runtime_tone = match state.active_host().map(|h| &h.status) {
        Some(HostStatus::Connected { .. }) => StatusTone::Green,
        Some(HostStatus::Reconnecting { .. } | HostStatus::SocketInactive) => StatusTone::Amber,
        Some(HostStatus::Error(_)) => StatusTone::Rose,
        Some(HostStatus::Stopped) | None => StatusTone::Muted,
    };

    let host_label = state
        .active_host()
        .map_or_else(|| "Host".to_string(), |h| h.label.clone());
    let summary_text = format!(
        "{} groups · {} nodes · {} links",
        graph.groups.len(),
        graph.nodes.len(),
        graph.edges.len()
    );
    let mode_buttons: Vec<AnyElement> = {
        let mut out = Vec::with_capacity(modes.len());
        for &mode in modes {
            out.push(mode_segment(mode, active_mode == mode, cx).into_any_element());
        }
        out
    };

    div()
        .w_full()
        .flex_1()
        .min_h(px(420.0))
        .flex()
        .flex_row()
        .overflow_hidden()
        .child(
            div()
                .flex_1()
                .min_w_0()
                .min_h(px(420.0))
                .h_full()
                .relative()
                .overflow_hidden()
                .child(if graph.nodes.is_empty() {
                    div()
                        .size_full()
                        .bg(tokens.bg_inset)
                        .flex()
                        .items_center()
                        .justify_center()
                        .p(px(24.0))
                        .child(EmptyState::new(
                            IconName::Share2,
                            "No Workloads to Map Yet",
                            "Start a container, deploy a Compose stack, or connect a host runtime to inspect its topology.",
                        ))
                        .into_any_element()
                } else {
                    render_topology_canvas(state, &graph, cx)
                })
                .child(
                    // Quiet top-left scope & host summary bar
                    div()
                        .absolute()
                        .top(px(14.0))
                        .left(px(14.0))
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            div()
                                .p(px(3.0))
                                .rounded(tokens.radius_control)
                                .bg(tokens.bg_elevated)
                                .border_1()
                                .border_color(tokens.line_hairline)
                                .flex()
                                .items_center()
                                .gap(px(2.0))
                                .children(mode_buttons),
                        )
                        .child(
                            div()
                                .h(px(30.0))
                                .px(px(10.0))
                                .rounded(tokens.radius_control)
                                .bg(tokens.bg_elevated)
                                .border_1()
                                .border_color(tokens.line_hairline)
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(StatusDot::new(runtime_tone))
                                .child(
                                    div()
                                        .text_size(px(12.0))
                                        .font_weight(gpui_kit::FontWeight::MEDIUM)
                                        .text_color(tokens.text_primary)
                                        .child(format!("{host_label} · {runtime_label}")),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.5))
                                        .text_color(tokens.text_muted)
                                        .child(summary_text),
                                ),
                        ),
                )
                .child(
                    // Bottom-right zoom control bar
                    div()
                        .absolute()
                        .bottom(px(14.0))
                        .right(px(14.0))
                        .p(px(3.0))
                        .rounded(tokens.radius_control)
                        .bg(tokens.bg_elevated)
                        .border_1()
                        .border_color(tokens.line_hairline)
                        .flex()
                        .items_center()
                        .gap(px(2.0))
                        .child(
                            PaneButton::new("topo-zoom-out", "−")
                                .ghost()
                                .compact_height()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.state.update(cx, |s, _| s.adjust_topology_zoom(-0.25));
                                    cx.notify();
                                })),
                        )
                        .child(
                            PaneButton::new(
                                "topo-zoom-reset",
                                format!("{:.0}%", state.topology_zoom * 100.0),
                            )
                            .ghost()
                            .compact_height()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.state.update(cx, |s, _| {
                                    s.topology_zoom = 1.0;
                                    s.topology_pan_x = 0.0;
                                    s.topology_pan_y = 0.0;
                                });
                                cx.notify();
                            })),
                        )
                        .child(
                            PaneButton::new("topo-zoom-in", "+")
                                .ghost()
                                .compact_height()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.state.update(cx, |s, _| s.adjust_topology_zoom(0.25));
                                    cx.notify();
                                })),
                        ),
                ),
        )
        .when_some(selected_node, |row, node| {
            row.child(render_topology_detail_panel(&graph, node, cx))
        })
        .into_any_element()
}

fn mode_segment(
    mode: TopologyMode,
    active: bool,
    cx: &mut Context<crate::shell::AppRoot>,
) -> impl IntoElement {
    let tokens = &cx.podpane_theme().tokens;
    let id = match mode {
        TopologyMode::Overview => "topo-mode-overview",
        TopologyMode::Compose => "topo-mode-compose",
        TopologyMode::Pod => "topo-mode-pod",
        TopologyMode::Quadlet => "topo-mode-quadlet",
    };
    div()
        .id(id)
        .test_support()
        .h(px(24.0))
        .px(px(10.0))
        .rounded(px(5.0))
        .bg(if active {
            tokens.bg_selected
        } else {
            gpui_kit::transparent_black()
        })
        .hover(|s| if active { s } else { s.bg(tokens.bg_hover) })
        .flex()
        .items_center()
        .text_size(px(12.0))
        .font_weight(if active {
            gpui_kit::FontWeight::SEMIBOLD
        } else {
            gpui_kit::FontWeight::MEDIUM
        })
        .text_color(if active {
            tokens.text_primary
        } else {
            tokens.text_secondary
        })
        .cursor_pointer()
        .on_click(cx.listener(move |this, _, _, cx| {
            this.state.update(cx, |s, _| {
                s.set_topology_mode(mode);
            });
            cx.notify();
        }))
        .child(mode.label())
}
