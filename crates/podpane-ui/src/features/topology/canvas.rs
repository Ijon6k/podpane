use gpui_kit::{
    AnyElement, Bounds, Context, Hsla, InteractiveElement, IntoElement, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, PathBuilder, Pixels, Point,
    ScrollEvent, Styled, Window, canvas, div, point, px,
};
use podpane_engine::TopologyGraph;

use crate::state::AppState;
use crate::theme::PodpaneThemeExt;

use super::node_card::render_topology_node_card;

const CORNER_ARC_BEZIER_FACTOR: f32 = 0.552_28;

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

    struct EdgeRenderItem {
        waypoints: Vec<(f32, f32)>,
        highlighted: bool,
        dimmed: bool,
    }

    let edge_items: Vec<EdgeRenderItem> = graph
        .edges
        .iter()
        .filter(|e| e.waypoints.len() >= 2)
        .map(|edge| {
            let is_connected = selected_id
                .as_deref()
                .is_some_and(|sel| edge.from_id == sel || edge.to_id == sel);
            let dimmed = selected_id.is_some() && !is_connected;
            EdgeRenderItem {
                waypoints: edge.waypoints.clone(),
                highlighted: is_connected,
                dimmed,
            }
        })
        .collect();

    let edge_default: Hsla = tokens.line_strong;
    let edge_highlight: Hsla = tokens.accent_default;
    let edge_dim: Hsla = tokens.line_hairline;

    let edges_layer = canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let corner_radius = 8.0 * zoom;
            // Paint non-highlighted edges first so active highlighted paths layer cleanly on top.
            for item in edge_items.iter().filter(|e| !e.highlighted) {
                let color = if item.dimmed { edge_dim } else { edge_default };
                paint_orthogonal_rounded_path(
                    window,
                    bounds,
                    &item.waypoints,
                    zoom,
                    pan_x,
                    pan_y,
                    corner_radius,
                    1.4,
                    color,
                );
            }
            for item in edge_items.iter().filter(|e| e.highlighted) {
                paint_orthogonal_rounded_path(
                    window,
                    bounds,
                    &item.waypoints,
                    zoom,
                    pan_x,
                    pan_y,
                    corner_radius,
                    2.2,
                    edge_highlight,
                );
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
        .children(graph.lanes.iter().map(|lane| {
            div()
                .absolute()
                .left(px(lane.x * zoom + pan_x))
                .top(px(26.0 * zoom + pan_y))
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(
                    div()
                        .text_size(px((11.0 * zoom).clamp(9.0, 14.0)))
                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                        .text_color(tokens.text_muted)
                        .child(lane.title.clone()),
                )
                .child(
                    div()
                        .text_size(px((10.5 * zoom).clamp(8.5, 13.0)))
                        .text_color(tokens.text_muted)
                        .child(format!("({})", lane.count)),
                )
        }))
        .children(graph.nodes.iter().enumerate().map(|(idx, node)| {
            let is_selected = selected_id.as_deref() == Some(node.id.as_str());
            let is_highlighted = is_selected || connected.contains(&node.id);
            let is_dimmed = selected_id.is_some() && !is_highlighted;
            render_topology_node_card(
                idx,
                node,
                zoom,
                pan_x,
                pan_y,
                is_selected,
                is_highlighted,
                is_dimmed,
                cx,
            )
        }))
        .into_any_element()
}

/// Paints an orthogonal polyline with crisp rounded 90-degree corners (zero S-curve wobble).
#[allow(clippy::too_many_arguments)]
fn paint_orthogonal_rounded_path(
    window: &mut Window,
    bounds: Bounds<Pixels>,
    waypoints: &[(f32, f32)],
    zoom: f32,
    pan_x: f32,
    pan_y: f32,
    corner_radius: f32,
    stroke_width: f32,
    color: Hsla,
) {
    if waypoints.len() < 2 {
        return;
    }

    let to_screen = |(wx, wy): (f32, f32)| -> (f32, f32) { (wx * zoom + pan_x, wy * zoom + pan_y) };
    let to_point = |x: f32, y: f32| -> Point<Pixels> {
        point(bounds.origin.x + px(x), bounds.origin.y + px(y))
    };

    let pts: Vec<(f32, f32)> = waypoints.iter().copied().map(to_screen).collect();
    let mut builder = PathBuilder::stroke(px(stroke_width));
    builder.move_to(to_point(pts[0].0, pts[0].1));

    for i in 1..(pts.len() - 1) {
        let prev = pts[i - 1];
        let curr = pts[i];
        let next = pts[i + 1];

        let dx1 = curr.0 - prev.0;
        let dy1 = curr.1 - prev.1;
        let len1 = dx1.hypot(dy1);

        let dx2 = next.0 - curr.0;
        let dy2 = next.1 - curr.1;
        let len2 = dx2.hypot(dy2);

        if len1 < 0.5 || len2 < 0.5 {
            builder.line_to(to_point(curr.0, curr.1));
            continue;
        }

        let u1 = (dx1 / len1, dy1 / len1);
        let u2 = (dx2 / len2, dy2 / len2);
        let r = corner_radius.min(len1 * 0.45).min(len2 * 0.45);

        let entry = (curr.0 - u1.0 * r, curr.1 - u1.1 * r);
        let exit = (curr.0 + u2.0 * r, curr.1 + u2.1 * r);
        let ctrl_a = (
            entry.0 + u1.0 * (r * CORNER_ARC_BEZIER_FACTOR),
            entry.1 + u1.1 * (r * CORNER_ARC_BEZIER_FACTOR),
        );
        let ctrl_b = (
            exit.0 - u2.0 * (r * CORNER_ARC_BEZIER_FACTOR),
            exit.1 - u2.1 * (r * CORNER_ARC_BEZIER_FACTOR),
        );

        builder.line_to(to_point(entry.0, entry.1));
        builder.cubic_bezier_to(
            to_point(exit.0, exit.1),
            to_point(ctrl_a.0, ctrl_a.1),
            to_point(ctrl_b.0, ctrl_b.1),
        );
    }

    if let Some(&(lx, ly)) = pts.last() {
        builder.line_to(to_point(lx, ly));
    }

    if let Ok(path) = builder.build() {
        window.paint_path(path, color);
    }
}
