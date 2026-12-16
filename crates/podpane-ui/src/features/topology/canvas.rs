use std::collections::HashMap;

use gpui_kit::{
    AnyElement, Context, Hsla, InteractiveElement, IntoElement, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, ParentElement, PathBuilder, ScrollEvent,
    StatefulInteractiveElement, Styled, TestSupportExt as _, canvas, div, point, px,
};
use podpane_engine::{TopologyGraph, TopologyNodeKind};

use crate::components::{BadgeTone, StatusBadge};
use crate::state::AppState;
use crate::theme::PodpaneThemeExt;

pub fn render_topology_canvas(
    state: &AppState,
    graph: &TopologyGraph,
    cx: &mut Context<crate::shell::AppRoot>,
) -> AnyElement {
    let tokens = cx.podpane_theme().tokens.clone();
    let zoom = state.topology_zoom.clamp(0.5, 2.0);
    let pan_x = state.topology_pan_x;
    let pan_y = state.topology_pan_y;
    let selected_id = state.selected_topology_node.clone();
    let connected = selected_id
        .as_deref()
        .map(|id| graph.connected_node_ids(id))
        .unwrap_or_default();

    let node_centers: HashMap<String, (f32, f32, f32, f32)> = graph
        .nodes
        .iter()
        .map(|n| (n.id.clone(), (n.x, n.y, n.width, n.height)))
        .collect();

    struct EdgeDraw {
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        dx: f32,
        highlighted: bool,
        dimmed: bool,
    }

    let edge_draws: Vec<EdgeDraw> = graph
        .edges
        .iter()
        .filter_map(|edge| {
            let (fx, fy, fw, fh) = node_centers.get(&edge.from_id)?;
            let (tx, ty, _tw, th) = node_centers.get(&edge.to_id)?;
            let x1 = (*fx + *fw) * zoom + pan_x;
            let y1 = (*fy + *fh * 0.5) * zoom + pan_y;
            let x2 = (*tx) * zoom + pan_x;
            let y2 = (*ty + *th * 0.5) * zoom + pan_y;
            let is_connected = selected_id
                .as_deref()
                .is_some_and(|sel| edge.from_id == sel || edge.to_id == sel);
            let dimmed = selected_id.is_some() && !is_connected;
            let dx = ((x2 - x1) * 0.5).max(32.0);
            Some(EdgeDraw {
                x1,
                y1,
                x2,
                y2,
                dx,
                highlighted: is_connected,
                dimmed,
            })
        })
        .collect();

    let edge_default: Hsla = tokens.line_strong;
    let edge_highlight: Hsla = tokens.accent_default;
    let edge_dim: Hsla = tokens.line_hairline;

    let edges_layer = canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            for edge in &edge_draws {
                let start = point(bounds.origin.x + px(edge.x1), bounds.origin.y + px(edge.y1));
                let end = point(bounds.origin.x + px(edge.x2), bounds.origin.y + px(edge.y2));
                let dx = edge.dx;
                let ctrl_a = point(start.x + px(dx), start.y);
                let ctrl_b = point(end.x - px(dx), end.y);

                let width = if edge.highlighted { 2.4 } else { 1.5 };
                let color = if edge.highlighted {
                    edge_highlight
                } else if edge.dimmed {
                    edge_dim
                } else {
                    edge_default
                };

                let mut builder = PathBuilder::stroke(px(width));
                builder.move_to(start);
                builder.cubic_bezier_to(end, ctrl_a, ctrl_b);
                if let Ok(path) = builder.build() {
                    window.paint_path(path, color);
                }
            }
        },
    )
    .absolute()
    .inset_0();

    div()
        .id("topology-canvas-viewport")
        .size_full()
        .relative()
        .overflow_hidden()
        .bg(tokens.bg_inset)
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                this.state.update(cx, |s, _| {
                    s.topology_dragging = true;
                    s.topology_drag_last_x = f32::from(ev.position.x);
                    s.topology_drag_last_y = f32::from(ev.position.y);
                });
            }),
        )
        .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, _, cx| {
            let x = f32::from(ev.position.x);
            let y = f32::from(ev.position.y);
            let mut moved = false;
            this.state.update(cx, |s, _| {
                if s.topology_dragging {
                    s.topology_pan_x += x - s.topology_drag_last_x;
                    s.topology_pan_y += y - s.topology_drag_last_y;
                    s.topology_drag_last_x = x;
                    s.topology_drag_last_y = y;
                    moved = true;
                }
            });
            if moved {
                cx.notify();
            }
        }))
        .on_mouse_up(
            MouseButton::Left,
            cx.listener(|this, _: &MouseUpEvent, _, cx| {
                this.state.update(cx, |s, _| {
                    s.topology_dragging = false;
                });
            }),
        )
        .on_scroll(cx.listener(|this, ev: &ScrollEvent, _, cx| {
            let dy = f32::from(ev.delta.pixel_delta(px(24.0)).y);
            if dy.abs() > 0.0 {
                let delta = if dy > 0.0 { 0.1 } else { -0.1 };
                this.state.update(cx, |s, _| {
                    s.adjust_topology_zoom(delta);
                });
                cx.notify();
            }
        }))
        .child(edges_layer)
        .children(graph.nodes.iter().enumerate().map(|(i, node)| {
            let nid = node.id.clone();
            let nid_click = nid.clone();
            let is_selected = selected_id.as_deref() == Some(nid.as_str());
            let is_highlighted = is_selected || connected.contains(&nid);
            let is_dimmed = selected_id.is_some() && !is_highlighted;

            let kind_tone = match node.kind {
                TopologyNodeKind::ExternalIngress => BadgeTone::Accent,
                TopologyNodeKind::Service
                | TopologyNodeKind::Pod
                | TopologyNodeKind::QuadletUnit => {
                    if node.active {
                        BadgeTone::Green
                    } else {
                        BadgeTone::Neutral
                    }
                }
                TopologyNodeKind::Network => BadgeTone::Accent,
                TopologyNodeKind::Volume => BadgeTone::Amber,
            };

            div()
                .id(("topo-node", i))
                .test_support()
                .absolute()
                .left(px(node.x * zoom + pan_x))
                .top(px(node.y * zoom + pan_y))
                .w(px(node.width * zoom))
                .h(px(node.height * zoom))
                .px(px(12.0 * zoom))
                .py(px(10.0 * zoom))
                .rounded(tokens.radius_card)
                .bg(if is_selected {
                    tokens.bg_selected
                } else {
                    tokens.bg_elevated
                })
                .border_1()
                .border_color(if is_highlighted {
                    tokens.accent_default
                } else {
                    tokens.line_hairline
                })
                .opacity(if is_dimmed { 0.45 } else { 1.0 })
                .shadow_sm()
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.state.update(cx, |s, _| {
                        if s.selected_topology_node.as_deref() == Some(nid_click.as_str()) {
                            s.selected_topology_node = None;
                        } else {
                            s.selected_topology_node = Some(nid_click.clone());
                        }
                    });
                    cx.notify();
                }))
                .flex()
                .flex_col()
                .justify_between()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(6.0))
                        .child(
                            div()
                                .text_size(px(12.5 * zoom))
                                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                .text_color(tokens.text_primary)
                                .child(node.label.clone()),
                        )
                        .child(StatusBadge::new(
                            node.badge.clone().unwrap_or_default(),
                            kind_tone,
                        )),
                )
                .child(
                    div()
                        .text_size(px(11.0 * zoom))
                        .text_color(tokens.text_muted)
                        .child(node.subtitle.clone()),
                )
        }))
        .into_any_element()
}
