use gpui_kit::assets::IconName;
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, TestSupportExt as _, div, px,
};
use podpane_core::model::ContainerId;
use podpane_engine::{TopologyEdge, TopologyGraph, TopologyNode, TopologyNodeKind};

use crate::components::{IconButton, PaneButton, StatusDot, StatusTone};
use crate::icons::lucide_icon;
use crate::state::{AppRoute, PodsSubTab};
use crate::theme::PodpaneThemeExt;

pub fn render_topology_detail_panel(
    graph: &TopologyGraph,
    node: &TopologyNode,
    cx: &mut Context<crate::shell::AppRoot>,
) -> AnyElement {
    let tokens = cx.podpane_theme().tokens.clone();
    let incident = graph.incident_edges(&node.id);
    let upstream = incident.upstream;
    let downstream = incident.downstream;
    let tone = match node.kind {
        TopologyNodeKind::Volume => {
            if node.active {
                StatusTone::Amber
            } else {
                StatusTone::Muted
            }
        }
        TopologyNodeKind::ExternalIngress
        | TopologyNodeKind::Network
        | TopologyNodeKind::Service
        | TopologyNodeKind::Pod
        | TopologyNodeKind::QuadletUnit => {
            if node.active {
                StatusTone::Green
            } else {
                StatusTone::Muted
            }
        }
    };

    div()
        .id("topo-detail-panel")
        .test_support()
        .w(px(284.0))
        .h_full()
        .flex_shrink_0()
        .bg(tokens.bg_elevated)
        .border_l_1()
        .border_color(tokens.line_hairline)
        .flex()
        .flex_col()
        .child(
            // Quiet minimalist header
            div()
                .px(px(16.0))
                .py(px(14.0))
                .border_b_1()
                .border_color(tokens.line_hairline)
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_size(px(11.0))
                                .font_weight(gpui_kit::FontWeight::MEDIUM)
                                .text_color(tokens.text_muted)
                                .child(node.kind.kind_label()),
                        )
                        .child(IconButton::new("topo-detail-close", IconName::X).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.state.update(cx, |s, _| {
                                    s.selected_topology_node = None;
                                });
                                cx.notify();
                            }),
                        )),
                )
                .child(
                    div()
                        .text_size(px(14.0))
                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                        .text_color(tokens.text_primary)
                        .truncate()
                        .child(node.label.clone()),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(StatusDot::new(tone))
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(tokens.text_secondary)
                                .child(node.status_text.clone()),
                        ),
                ),
        )
        .child(
            div()
                .id("topo-detail-scroll")
                .flex_1()
                .min_h_0()
                .overflow_y_scrollbar()
                .px(px(16.0))
                .py(px(12.0))
                .flex()
                .flex_col()
                .gap(px(16.0))
                .when(!node.details.is_empty(), |col| {
                    col.child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                    .text_color(tokens.text_muted)
                                    .child("Details"),
                            )
                            .children(node.details.iter().map(|(k, v)| {
                                let is_technical = matches!(
                                    k.as_str(),
                                    "Container ID"
                                        | "Infra ID"
                                        | "Ports"
                                        | "Bindings"
                                        | "Subnet"
                                        | "Gateway"
                                        | "Mountpoint"
                                        | "Working Dir"
                                        | "TCP"
                                        | "UDP"
                                        | "Main PID"
                                );
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.0))
                                    .child(
                                        div()
                                            .text_size(px(11.0))
                                            .text_color(tokens.text_muted)
                                            .child(k.clone()),
                                    )
                                    .child(
                                        div()
                                            .when(is_technical, |el| {
                                                el.font_family("JetBrainsMono Nerd Font")
                                                    .text_size(px(11.5))
                                            })
                                            .when(!is_technical, |el| el.text_size(px(12.0)))
                                            .text_color(tokens.text_primary)
                                            .truncate()
                                            .child(v.clone()),
                                    )
                            })),
                    )
                })
                .when(!upstream.is_empty(), |col| {
                    col.child(render_connection_section("Upstream", &upstream, false, cx))
                })
                .when(!downstream.is_empty(), |col| {
                    col.child(render_connection_section(
                        "Downstream",
                        &downstream,
                        true,
                        cx,
                    ))
                }),
        )
        .child(render_contextual_actions(node, cx))
        .into_any_element()
}

fn render_connection_section(
    title: &'static str,
    links: &[(&TopologyEdge, &TopologyNode)],
    outgoing: bool,
    cx: &mut Context<crate::shell::AppRoot>,
) -> AnyElement {
    let tokens = &cx.podpane_theme().tokens;
    div()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .child(
            div()
                .text_size(px(11.0))
                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                .text_color(tokens.text_muted)
                .child(format!("{title} ({})", links.len())),
        )
        .children(links.iter().enumerate().map(|(i, (edge, peer))| {
            let peer_id = peer.id.clone();
            div()
                .id(("topo-peer", if outgoing { i } else { i + 1000 }))
                .h(px(30.0))
                .px(px(8.0))
                .rounded(tokens.radius_control)
                .bg(tokens.bg_control)
                .border_1()
                .border_color(tokens.line_hairline)
                .cursor_pointer()
                .hover(|s| s.bg(tokens.bg_hover))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.state.update(cx, |s, _| {
                        s.selected_topology_node = Some(peer_id.clone());
                    });
                    cx.notify();
                }))
                .flex()
                .items_center()
                .justify_between()
                .gap(px(6.0))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(px(12.0))
                        .font_weight(gpui_kit::FontWeight::MEDIUM)
                        .text_color(tokens.text_primary)
                        .truncate()
                        .child(peer.label.clone()),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(4.0))
                        .child(
                            div()
                                .font_family("JetBrainsMono Nerd Font")
                                .text_size(px(10.5))
                                .text_color(tokens.text_muted)
                                .child(edge.label.clone()),
                        )
                        .child(lucide_icon(
                            IconName::ChevronRight,
                            px(12.0),
                            tokens.text_muted,
                        )),
                )
        }))
        .into_any_element()
}

fn render_contextual_actions(
    node: &TopologyNode,
    cx: &mut Context<crate::shell::AppRoot>,
) -> AnyElement {
    let tokens = &cx.podpane_theme().tokens;
    let entity_id = node.entity_id.clone();

    let buttons = match (node.kind, entity_id) {
        (TopologyNodeKind::Service, Some(cid)) => {
            let cid_inspect = cid.clone();
            let cid_logs = cid;
            let name_logs = node.label.clone();
            vec![
                PaneButton::new("topo-act-inspect", "Inspect")
                    .secondary()
                    .compact_height()
                    .icon(IconName::Box)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.trigger_container_inspect(ContainerId::new(cid_inspect.clone()), cx);
                    }))
                    .into_any_element(),
                PaneButton::new("topo-act-logs", "Logs")
                    .secondary()
                    .compact_height()
                    .icon(IconName::ScrollText)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.trigger_container_logs(
                            ContainerId::new(cid_logs.clone()),
                            name_logs.clone(),
                            cx,
                        );
                    }))
                    .into_any_element(),
            ]
        }
        (TopologyNodeKind::Pod, _) => vec![
            PaneButton::new("topo-act-pods", "Open Pods")
                .secondary()
                .compact_height()
                .on_click(cx.listener(|this, _, _, cx| {
                    this.state.update(cx, |s, _| {
                        s.pods_sub_tab = PodsSubTab::Pods;
                        s.navigate(AppRoute::PodsQuadlets);
                    });
                    cx.notify();
                }))
                .into_any_element(),
        ],
        (TopologyNodeKind::QuadletUnit, _) => vec![
            PaneButton::new("topo-act-quadlets", "Open Quadlets")
                .secondary()
                .compact_height()
                .on_click(cx.listener(|this, _, _, cx| {
                    this.state.update(cx, |s, _| {
                        s.pods_sub_tab = PodsSubTab::Quadlets;
                        s.navigate(AppRoute::PodsQuadlets);
                    });
                    cx.notify();
                }))
                .into_any_element(),
        ],
        (TopologyNodeKind::Network, _) => vec![
            PaneButton::new("topo-act-networks", "Open Networks")
                .secondary()
                .compact_height()
                .on_click(cx.listener(|this, _, _, cx| {
                    this.state.update(cx, |s, _| {
                        s.navigate(AppRoute::Networks);
                    });
                    cx.notify();
                }))
                .into_any_element(),
        ],
        (TopologyNodeKind::Volume, _) => vec![
            PaneButton::new("topo-act-volumes", "Open Volumes")
                .secondary()
                .compact_height()
                .on_click(cx.listener(|this, _, _, cx| {
                    this.state.update(cx, |s, _| {
                        s.navigate(AppRoute::Volumes);
                    });
                    cx.notify();
                }))
                .into_any_element(),
        ],
        _ => Vec::new(),
    };

    if buttons.is_empty() {
        return div().into_any_element();
    }

    div()
        .px(px(16.0))
        .py(px(12.0))
        .border_t_1()
        .border_color(tokens.line_hairline)
        .flex()
        .items_center()
        .gap(px(8.0))
        .children(buttons)
        .into_any_element()
}
