use gpui_kit::assets::IconName;
use gpui_kit::{
    AnyElement, Bounds, Context, Hsla, InteractiveElement, IntoElement, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, PathBuilder, Pixels, Point,
    ScrollEvent, Styled, TestSupportExt as _, Window, canvas, div, point, px,
};
use podpane_engine::{TopologyGraph, TopologyGroup, TopologyGroupKind};

use crate::components::{StatusDot, StatusTone};
use crate::icons::lucide_icon;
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
    let selected_group_id = selected_id
        .as_deref()
        .and_then(|id| graph.node_by_id(id))
        .and_then(|node| node.group_id.clone());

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
        .children(graph.groups.iter().map(|group| {
            let is_selected = selected_group_id.as_deref() == Some(group.id.as_str());
            render_topology_group_panel(group, zoom, pan_x, pan_y, is_selected, cx)
        }))
        .child(edges_layer)
        .children(graph.lanes.iter().map(|lane| {
            div()
                .absolute()
                .left(px(lane.x * zoom + pan_x))
                .top(px(lane.y * zoom + pan_y))
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(
                    div()
                        .text_size(px((10.5 * zoom).clamp(9.0, 14.0)))
                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                        .text_color(tokens.text_muted)
                        .child(lane.title.clone()),
                )
                .child(
                    div()
                        .text_size(px((10.0 * zoom).clamp(8.5, 13.0)))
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

fn group_visuals(kind: TopologyGroupKind, tokens: &crate::theme::UiTokens) -> (IconName, Hsla) {
    match kind {
        TopologyGroupKind::Compose => (IconName::Layers, tokens.accent_default),
        TopologyGroupKind::Standalone => (IconName::Box, tokens.text_secondary),
        TopologyGroupKind::Pod => (IconName::Boxes, tokens.status_amber),
        TopologyGroupKind::Quadlet => (IconName::Terminal, tokens.status_green),
        TopologyGroupKind::Unattached => (IconName::Database, tokens.text_muted),
    }
}

fn group_tone(group: &TopologyGroup) -> StatusTone {
    let status = group.status_text.to_ascii_lowercase();
    if status.contains("failed") || status.contains("degraded") || status.contains("error") {
        StatusTone::Rose
    } else if group.active {
        StatusTone::Green
    } else {
        StatusTone::Muted
    }
}

fn render_topology_group_panel(
    group: &TopologyGroup,
    zoom: f32,
    pan_x: f32,
    pan_y: f32,
    is_selected: bool,
    cx: &mut Context<crate::shell::AppRoot>,
) -> AnyElement {
    let tokens = cx.podpane_theme().tokens.clone();
    let (icon, accent) = group_visuals(group.kind, &tokens);
    let border_color = if is_selected {
        tokens.accent_default
    } else if group.kind == TopologyGroupKind::Pod {
        tokens.status_amber_line
    } else {
        tokens.line_hairline
    };
    let pill_bg = match group.kind {
        TopologyGroupKind::Pod => tokens.status_amber_soft,
        TopologyGroupKind::Quadlet => tokens.status_green_soft,
        TopologyGroupKind::Compose => tokens.accent_soft,
        TopologyGroupKind::Standalone | TopologyGroupKind::Unattached => tokens.bg_control,
    };
    let pill_fg = match group.kind {
        TopologyGroupKind::Pod => tokens.status_amber,
        TopologyGroupKind::Quadlet => tokens.status_green,
        TopologyGroupKind::Compose => tokens.accent_fg,
        TopologyGroupKind::Standalone | TopologyGroupKind::Unattached => tokens.text_muted,
    };

    div()
        .id(format!("topo-group-{}", group.id))
        .test_support()
        .absolute()
        .left(px(group.x * zoom + pan_x))
        .top(px(group.y * zoom + pan_y))
        .w(px(group.width * zoom))
        .h(px(group.height * zoom))
        .rounded(tokens.radius_card)
        .bg(tokens.bg_shell)
        .border_1()
        .border_color(border_color)
        .overflow_hidden()
        .child(
            div()
                .absolute()
                .left(px(0.0))
                .top(px(0.0))
                .w(px((3.0 * zoom).max(2.0)))
                .h_full()
                .bg(accent),
        )
        .child(
            div()
                .h(px(50.0 * zoom))
                .pl(px(14.0 * zoom))
                .pr(px(12.0 * zoom))
                .flex()
                .flex_col()
                .justify_center()
                .gap(px(2.0 * zoom))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(7.0 * zoom))
                        .child(lucide_icon(
                            icon,
                            px((14.0 * zoom).clamp(11.0, 20.0)),
                            accent,
                        ))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_size(px((13.0 * zoom).clamp(11.0, 20.0)))
                                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                .text_color(tokens.text_primary)
                                .truncate()
                                .child(group.label.clone()),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .px(px(6.0 * zoom))
                                .py(px(2.0 * zoom))
                                .rounded(px(4.0))
                                .bg(pill_bg)
                                .text_size(px((9.0 * zoom).clamp(8.0, 13.0)))
                                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                .text_color(pill_fg)
                                .child(group.kind.label().to_uppercase()),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .flex()
                                .items_center()
                                .gap(px(5.0 * zoom))
                                .child(StatusDot::new(group_tone(group)))
                                .child(
                                    div()
                                        .text_size(px((10.5 * zoom).clamp(9.0, 15.0)))
                                        .text_color(tokens.text_secondary)
                                        .child(group.status_text.clone()),
                                ),
                        ),
                )
                .child(
                    div()
                        .pl(px(21.0 * zoom))
                        .text_size(px((10.5 * zoom).clamp(9.0, 15.0)))
                        .text_color(tokens.text_muted)
                        .truncate()
                        .child(group.subtitle.clone()),
                ),
        )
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
