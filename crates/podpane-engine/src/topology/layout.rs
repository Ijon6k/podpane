use std::collections::HashMap;

use podpane_core::model::RuntimeKind;

use super::{
    TopologyColumn, TopologyEdge, TopologyGraph, TopologyLaneHeader, TopologyMode, TopologyNode,
};

const ENTRY_X: f32 = 48.0;
const COMPUTE_X: f32 = 368.0;
const INFRA_X: f32 = 720.0;

const TOP_OFFSET_Y: f32 = 58.0;
const NODE_GAP_Y: f32 = 16.0;
const GROUP_GAP_Y: f32 = 14.0;
const LANE_GUTTER_PADDING: f32 = 22.0;

/// Assigns deterministic O(V + E) layered coordinates and routes orthogonal edge channels.
pub fn apply_layered_orthogonal_layout(
    mode: TopologyMode,
    runtime: RuntimeKind,
    mut entries: Vec<TopologyNode>,
    mut computes: Vec<TopologyNode>,
    mut infras: Vec<TopologyNode>,
    mut edges: Vec<TopologyEdge>,
) -> TopologyGraph {
    // Sort Compute nodes deterministically by group (stack/pod/quadlet) with active nodes first.
    computes.sort_by(|a, b| {
        let ga = a.group_label.as_deref().unwrap_or("");
        let gb = b.group_label.as_deref().unwrap_or("");
        ga.cmp(gb)
            .then_with(|| b.active.cmp(&a.active))
            .then_with(|| a.id.cmp(&b.id))
    });

    let compute_rank: HashMap<String, usize> = computes
        .iter()
        .enumerate()
        .map(|(i, n)| (n.id.clone(), i))
        .collect();

    // Fixed 2-pass barycenter ordering (guaranteed linear time, zero convergence loops).
    sort_by_barycenter(&mut entries, &edges, &compute_rank, false);
    sort_by_barycenter(&mut infras, &edges, &compute_rank, true);

    layout_column_grouped(&mut entries, ENTRY_X, false);
    layout_column_grouped(&mut computes, COMPUTE_X, true);
    layout_column_grouped(&mut infras, INFRA_X, false);

    let lanes = build_lane_headers(mode, entries.len(), computes.len(), infras.len());

    let mut nodes = Vec::with_capacity(entries.len() + computes.len() + infras.len());
    nodes.extend(entries);
    nodes.extend(computes);
    nodes.extend(infras);

    route_orthogonal_channels(&nodes, &mut edges);

    TopologyGraph {
        mode,
        runtime,
        nodes,
        edges,
        lanes,
    }
}

fn sort_by_barycenter(
    column_nodes: &mut [TopologyNode],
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

    column_nodes.sort_by(|a, b| {
        let ba = counts
            .get(a.id.as_str())
            .filter(|c| **c > 0)
            .map(|c| scores.get(a.id.as_str()).copied().unwrap_or(0.0) / (*c as f32));
        let bb = counts
            .get(b.id.as_str())
            .filter(|c| **c > 0)
            .map(|c| scores.get(b.id.as_str()).copied().unwrap_or(0.0) / (*c as f32));

        match (ba, bb) {
            (Some(sa), Some(sb)) => sa.total_cmp(&sb).then_with(|| a.id.cmp(&b.id)),
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (None, None) => b.active.cmp(&a.active).then_with(|| a.id.cmp(&b.id)),
        }
    });
}

fn layout_column_grouped(nodes: &mut [TopologyNode], x: f32, add_group_gap: bool) {
    let mut current_y = TOP_OFFSET_Y;
    let mut prev_group: Option<String> = None;

    for node in nodes {
        if add_group_gap
            && let Some(prev) = &prev_group
            && node.group_label.as_ref() != Some(prev)
        {
            current_y += GROUP_GAP_Y;
        }
        node.x = x;
        node.y = current_y;
        current_y += node.height + NODE_GAP_Y;
        prev_group = node.group_label.clone();
    }
}

fn build_lane_headers(
    mode: TopologyMode,
    entry_count: usize,
    compute_count: usize,
    infra_count: usize,
) -> Vec<TopologyLaneHeader> {
    let (entry_title, compute_title, infra_title) = match mode {
        TopologyMode::Overview => ("Ingress", "Workloads", "Networks & Storage"),
        TopologyMode::Compose => ("Exposed Ports", "Compose Services", "Networks & Storage"),
        TopologyMode::Pod => ("Pod Ingress", "Pods", "Networks"),
        TopologyMode::Quadlet => ("Systemd Units", "Quadlet Units", "Network & Volume Units"),
    };

    let mut lanes = Vec::new();
    if entry_count > 0 {
        lanes.push(TopologyLaneHeader {
            column: TopologyColumn::Entry,
            title: entry_title.to_string(),
            x: ENTRY_X,
            count: entry_count,
        });
    }
    if compute_count > 0 {
        lanes.push(TopologyLaneHeader {
            column: TopologyColumn::Compute,
            title: compute_title.to_string(),
            x: COMPUTE_X,
            count: compute_count,
        });
    }
    if infra_count > 0 {
        lanes.push(TopologyLaneHeader {
            column: TopologyColumn::Infra,
            title: infra_title.to_string(),
            x: INFRA_X,
            count: infra_count,
        });
    }
    lanes
}

fn route_orthogonal_channels(nodes: &[TopologyNode], edges: &mut [TopologyEdge]) {
    let node_boxes: HashMap<&str, (TopologyColumn, f32, f32, f32, f32)> = nodes
        .iter()
        .map(|n| (n.id.as_str(), (n.column, n.x, n.y, n.width, n.height)))
        .collect();

    // Group edges into left-column -> right-column corridors so each corridor gets staggered bus tracks.
    let mut corridor_indices: HashMap<(u8, u8), Vec<usize>> = HashMap::new();
    for (idx, edge) in edges.iter().enumerate() {
        let Some(&(fc, ..)) = node_boxes.get(edge.from_id.as_str()) else {
            continue;
        };
        let Some(&(tc, ..)) = node_boxes.get(edge.to_id.as_str()) else {
            continue;
        };
        corridor_indices
            .entry((fc as u8, tc as u8))
            .or_default()
            .push(idx);
    }

    for (_, indices) in corridor_indices {
        let total = indices.len().max(1);
        for (slot, edge_idx) in indices.into_iter().enumerate() {
            let edge = &mut edges[edge_idx];
            let Some(&(_fc, fx, fy, fw, fh)) = node_boxes.get(edge.from_id.as_str()) else {
                continue;
            };
            let Some(&(_tc, tx, ty, _tw, th)) = node_boxes.get(edge.to_id.as_str()) else {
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
                // Keep slots ordered cleanly inside [0.15, 0.85] across up to 7 parallel tracks.
                let track = slot % 7;
                0.15 + (track as f32 / 6.0) * 0.70
            };
            let mid_x = min_gutter + span * lane_fraction;

            edge.waypoints = vec![(x1, y1), (mid_x, y1), (mid_x, y2), (x2, y2)];
        }
    }
}
