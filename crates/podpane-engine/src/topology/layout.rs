use std::collections::HashMap;

use podpane_core::model::RuntimeKind;

use super::{
    TopologyColumn, TopologyEdge, TopologyGraph, TopologyGroup, TopologyGroupKind,
    TopologyLaneHeader, TopologyMode, TopologyNode,
};

const GROUP_X: f32 = 32.0;
const GROUP_TOP: f32 = 78.0;
const GROUP_PAD_X: f32 = 20.0;
const GROUP_HEADER_H: f32 = 50.0;
const LANE_HEADER_H: f32 = 26.0;
const GROUP_BODY_TOP_GAP: f32 = 6.0;
const GROUP_BOTTOM_PAD: f32 = 20.0;
const GROUP_GAP_Y: f32 = 22.0;
const COLUMN_GAP: f32 = 38.0;
const NODE_GAP_Y: f32 = 12.0;
const LANE_GUTTER_PADDING: f32 = 20.0;

/// Assigns deterministic grouped cluster coordinates and routes orthogonal edge channels.
pub fn apply_grouped_orthogonal_layout(
    mode: TopologyMode,
    runtime: RuntimeKind,
    mut groups: Vec<TopologyGroup>,
    mut nodes: Vec<TopologyNode>,
    mut edges: Vec<TopologyEdge>,
) -> TopologyGraph {
    let mut cursor_y = GROUP_TOP;
    let mut lanes = Vec::new();

    for group in &mut groups {
        let member_indices: Vec<usize> = nodes
            .iter()
            .enumerate()
            .filter(|(_, node)| node.group_id.as_deref() == Some(group.id.as_str()))
            .map(|(idx, _)| idx)
            .collect();

        let mut compute_indices: Vec<usize> = member_indices
            .iter()
            .copied()
            .filter(|&i| nodes[i].column == TopologyColumn::Compute)
            .collect();
        let mut entry_indices: Vec<usize> = member_indices
            .iter()
            .copied()
            .filter(|&i| nodes[i].column == TopologyColumn::Entry)
            .collect();
        let mut infra_indices: Vec<usize> = member_indices
            .iter()
            .copied()
            .filter(|&i| nodes[i].column == TopologyColumn::Infra)
            .collect();

        compute_indices.sort_by(|&a, &b| {
            let na = &nodes[a];
            let nb = &nodes[b];
            nb.active
                .cmp(&na.active)
                .then_with(|| na.label.cmp(&nb.label))
                .then_with(|| na.id.cmp(&nb.id))
        });
        let compute_rank: HashMap<String, usize> = compute_indices
            .iter()
            .enumerate()
            .map(|(rank, &idx)| (nodes[idx].id.clone(), rank))
            .collect();

        sort_by_barycenter(&mut entry_indices, &nodes, &edges, &compute_rank, false);
        sort_by_barycenter(&mut infra_indices, &nodes, &edges, &compute_rank, true);

        let columns = [
            (TopologyColumn::Entry, entry_indices),
            (TopologyColumn::Compute, compute_indices),
            (TopologyColumn::Infra, infra_indices),
        ];

        let active_columns: Vec<(TopologyColumn, Vec<usize>, f32)> = columns
            .into_iter()
            .filter(|(_, indices)| !indices.is_empty())
            .map(|(col, indices)| {
                let width = indices
                    .iter()
                    .map(|&idx| nodes[idx].width)
                    .fold(0.0_f32, f32::max)
                    .max(160.0);
                (col, indices, width)
            })
            .collect();

        let widths_sum: f32 = active_columns.iter().map(|(_, _, w)| *w).sum();
        let gaps = COLUMN_GAP * (active_columns.len().saturating_sub(1) as f32);
        group.x = GROUP_X;
        group.y = cursor_y;
        group.width = (GROUP_PAD_X * 2.0 + widths_sum + gaps).max(280.0);

        let lane_y = group.y + GROUP_HEADER_H;
        let column_top = lane_y + LANE_HEADER_H + GROUP_BODY_TOP_GAP;
        let mut column_x = group.x + GROUP_PAD_X;
        let mut max_column_height = 0.0_f32;

        for (column, indices, width) in active_columns {
            let mut y = column_top;
            for &idx in &indices {
                nodes[idx].x = column_x;
                nodes[idx].y = y;
                y += nodes[idx].height + NODE_GAP_Y;
            }
            let column_height = (y - column_top - NODE_GAP_Y).max(0.0);
            max_column_height = max_column_height.max(column_height);

            let title = lane_title(group.kind, mode, column);
            lanes.push(TopologyLaneHeader {
                column,
                title: title.to_string(),
                x: column_x,
                y: lane_y,
                count: indices.len(),
                group_id: Some(group.id.clone()),
            });
            column_x += width + COLUMN_GAP;
        }

        group.height = GROUP_HEADER_H
            + LANE_HEADER_H
            + GROUP_BODY_TOP_GAP
            + max_column_height
            + GROUP_BOTTOM_PAD;
        cursor_y = group.y + group.height + GROUP_GAP_Y;
    }

    route_orthogonal_channels(&nodes, &mut edges);

    TopologyGraph {
        mode,
        runtime,
        groups,
        nodes,
        edges,
        lanes,
    }
}

fn sort_by_barycenter(
    column_indices: &mut [usize],
    nodes: &[TopologyNode],
    edges: &[TopologyEdge],
    anchor_rank: &HashMap<String, usize>,
    target_side: bool,
) {
    let mut scores: HashMap<&str, f32> = HashMap::new();
    let mut counts: HashMap<&str, usize> = HashMap::new();

    for edge in edges {
        let (node_key, anchor_key) = if target_side {
            (edge.to_id.as_str(), edge.from_id.as_str())
        } else {
            (edge.from_id.as_str(), edge.to_id.as_str())
        };
        if let Some(&rank) = anchor_rank.get(anchor_key) {
            *scores.entry(node_key).or_insert(0.0) += rank as f32;
            *counts.entry(node_key).or_insert(0) += 1;
        }
    }

    column_indices.sort_by(|&a, &b| {
        let na = &nodes[a];
        let nb = &nodes[b];
        let ba = counts
            .get(na.id.as_str())
            .filter(|c| **c > 0)
            .map(|c| scores.get(na.id.as_str()).copied().unwrap_or(0.0) / (*c as f32));
        let bb = counts
            .get(nb.id.as_str())
            .filter(|c| **c > 0)
            .map(|c| scores.get(nb.id.as_str()).copied().unwrap_or(0.0) / (*c as f32));

        match (ba, bb) {
            (Some(sa), Some(sb)) => sa.total_cmp(&sb).then_with(|| na.id.cmp(&nb.id)),
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (None, None) => nb
                .active
                .cmp(&na.active)
                .then_with(|| na.label.cmp(&nb.label))
                .then_with(|| na.id.cmp(&nb.id)),
        }
    });
}

fn lane_title(
    kind: TopologyGroupKind,
    _mode: TopologyMode,
    column: TopologyColumn,
) -> &'static str {
    match (kind, column) {
        (TopologyGroupKind::Compose, TopologyColumn::Entry) => "Published Ports",
        (TopologyGroupKind::Compose, TopologyColumn::Compute) => "Compose Services",
        (TopologyGroupKind::Compose, TopologyColumn::Infra) => "Networks & Volumes",
        (TopologyGroupKind::Standalone, TopologyColumn::Entry) => "Published Ports",
        (TopologyGroupKind::Standalone, TopologyColumn::Compute) => "Containers",
        (TopologyGroupKind::Standalone, TopologyColumn::Infra) => "Networks & Volumes",
        (TopologyGroupKind::Pod, TopologyColumn::Entry) => "Pod Ports",
        (TopologyGroupKind::Pod, TopologyColumn::Compute) => "Pod & Member Containers",
        (TopologyGroupKind::Pod, TopologyColumn::Infra) => "Shared Networks & Volumes",
        (TopologyGroupKind::Quadlet, TopologyColumn::Entry) => "Systemd Units",
        (TopologyGroupKind::Quadlet, TopologyColumn::Compute) => "Quadlet Units",
        (TopologyGroupKind::Quadlet, TopologyColumn::Infra) => "Network & Volume Units",
        (TopologyGroupKind::Unattached, TopologyColumn::Entry) => "Resources",
        (TopologyGroupKind::Unattached, TopologyColumn::Compute) => "Resources",
        (TopologyGroupKind::Unattached, TopologyColumn::Infra) => "Unattached Resources",
    }
}

fn route_orthogonal_channels(nodes: &[TopologyNode], edges: &mut [TopologyEdge]) {
    let node_boxes: HashMap<&str, (TopologyColumn, &str, f32, f32, f32, f32)> = nodes
        .iter()
        .map(|n| {
            (
                n.id.as_str(),
                (
                    n.column,
                    n.group_id.as_deref().unwrap_or(""),
                    n.x,
                    n.y,
                    n.width,
                    n.height,
                ),
            )
        })
        .collect();

    // Edges sharing a group and column corridor get staggered bus tracks inside that group only.
    let mut corridor_indices: HashMap<(String, u8, u8), Vec<usize>> = HashMap::new();
    for (idx, edge) in edges.iter().enumerate() {
        let Some(&(fc, group, ..)) = node_boxes.get(edge.from_id.as_str()) else {
            continue;
        };
        let Some(&(tc, ..)) = node_boxes.get(edge.to_id.as_str()) else {
            continue;
        };
        corridor_indices
            .entry((group.to_string(), fc as u8, tc as u8))
            .or_default()
            .push(idx);
    }

    for (_, indices) in corridor_indices {
        let total = indices.len().max(1);
        for (slot, edge_idx) in indices.into_iter().enumerate() {
            let edge = &mut edges[edge_idx];
            let Some(&(_fc, _fg, fx, fy, fw, fh)) = node_boxes.get(edge.from_id.as_str()) else {
                continue;
            };
            let Some(&(_tc, _tg, tx, ty, _tw, th)) = node_boxes.get(edge.to_id.as_str()) else {
                continue;
            };

            let x1 = fx + fw;
            let y1 = fy + fh * 0.5;
            let x2 = tx;
            let y2 = ty + th * 0.5;

            if (y2 - y1).abs() < 1.0 {
                edge.waypoints = vec![(x1, y1), (x2, y2)];
                continue;
            }

            let min_gutter = x1 + LANE_GUTTER_PADDING;
            let max_gutter = (x2 - LANE_GUTTER_PADDING).max(min_gutter);
            let span = max_gutter - min_gutter;
            let lane_fraction = if total <= 1 {
                0.5
            } else {
                let track = slot % 7;
                0.15 + (track as f32 / 6.0) * 0.70
            };
            let mid_x = min_gutter + span * lane_fraction;

            edge.waypoints = vec![(x1, y1), (mid_x, y1), (mid_x, y2), (x2, y2)];
        }
    }
}
