use std::collections::{HashMap, HashSet};

use podpane_core::model::{
    ContainerState, ContainerSummary, NetworkDriver, PortBinding, QuadletKind, RuntimeKind,
    SystemdActiveState, SystemdScope,
};

use crate::manager::HostSnapshot;

use super::layout::apply_layered_orthogonal_layout;
use super::{
    TopologyColumn, TopologyEdge, TopologyGraph, TopologyMode, TopologyNode, TopologyNodeKind,
};

struct GraphAccumulator {
    entries: Vec<TopologyNode>,
    computes: Vec<TopologyNode>,
    infras: Vec<TopologyNode>,
    edges: Vec<TopologyEdge>,
    seen_nodes: HashSet<String>,
    seen_edges: HashSet<(String, String)>,
}

impl GraphAccumulator {
    fn new() -> Self {
        Self {
            entries: Vec::new(),
            computes: Vec::new(),
            infras: Vec::new(),
            edges: Vec::new(),
            seen_nodes: HashSet::new(),
            seen_edges: HashSet::new(),
        }
    }

    fn push_entry(&mut self, node: TopologyNode) {
        if self.seen_nodes.insert(node.id.clone()) {
            self.entries.push(node);
        }
    }

    fn push_compute(&mut self, node: TopologyNode) {
        if self.seen_nodes.insert(node.id.clone()) {
            self.computes.push(node);
        }
    }

    fn push_infra(&mut self, node: TopologyNode) {
        if self.seen_nodes.insert(node.id.clone()) {
            self.infras.push(node);
        }
    }

    fn push_edge(&mut self, from_id: String, to_id: String, label: impl Into<String>) {
        if from_id == to_id {
            return;
        }
        let key = (from_id.clone(), to_id.clone());
        if self.seen_edges.insert(key) {
            self.edges.push(TopologyEdge {
                from_id,
                to_id,
                label: label.into(),
                waypoints: Vec::new(),
            });
        }
    }
}

/// Builds a unified, host-accurate topology graph for the requested mode and snapshot.
pub fn build_topology_graph(mode: TopologyMode, snapshot: &HostSnapshot) -> TopologyGraph {
    let mut acc = GraphAccumulator::new();
    let is_podman = matches!(
        snapshot.runtime,
        RuntimeKind::PodmanRootless | RuntimeKind::PodmanRootful
    );

    match mode {
        TopologyMode::Overview => {
            append_compose_and_infra(&mut acc, snapshot);
            if is_podman {
                append_pods(&mut acc, snapshot, false);
                append_quadlets(&mut acc, snapshot, false);
            }
        }
        TopologyMode::Compose => {
            append_compose_and_infra(&mut acc, snapshot);
        }
        TopologyMode::Pod => {
            append_pods(&mut acc, snapshot, true);
        }
        TopologyMode::Quadlet => {
            append_quadlets(&mut acc, snapshot, true);
        }
    }

    apply_layered_orthogonal_layout(
        mode,
        snapshot.runtime,
        acc.entries,
        acc.computes,
        acc.infras,
        acc.edges,
    )
}

fn clean_container_name(raw: &str) -> &str {
    raw.trim_start_matches('/')
}

fn container_state_label(state: &ContainerState) -> &'static str {
    match state {
        ContainerState::Running => "Running",
        ContainerState::Paused => "Paused",
        ContainerState::Restarting => "Restarting",
        ContainerState::Created => "Created",
        ContainerState::Dead => "Dead",
        ContainerState::Exited {
            oom_killed: true, ..
        } => "OOMKilled",
        ContainerState::Exited { .. } => "Exited",
    }
}

fn format_port_summary(ports: &[PortBinding]) -> String {
    let first = ports
        .first()
        .map(|p| format!("{}:{}", p.host_port, p.container_port))
        .unwrap_or_default();
    if ports.len() > 1 {
        format!("{first} +{}", ports.len() - 1)
    } else {
        first
    }
}

fn format_bytes_short(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.1} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.0} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

fn build_container_lookup(containers: &[ContainerSummary]) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for c in containers {
        let name = clean_container_name(&c.name);
        let node_id = format!("svc:{name}");
        map.insert(name.to_string(), node_id.clone());
        map.insert(c.name.clone(), node_id.clone());
        map.insert(c.id.as_str().to_string(), node_id.clone());
        if c.id.as_str().len() >= 12 {
            map.insert(c.id.as_str()[..12].to_string(), node_id);
        }
    }
    map
}

fn append_compose_and_infra(acc: &mut GraphAccumulator, snapshot: &HostSnapshot) {
    let container_lookup = build_container_lookup(&snapshot.containers);

    for container in &snapshot.containers {
        let cname = clean_container_name(&container.name);
        let compute_id = format!("svc:{cname}");
        let stack_label = container
            .stack
            .clone()
            .unwrap_or_else(|| "Standalone".to_string());
        let running = matches!(container.state, ContainerState::Running);
        let status_text = container_state_label(&container.state).to_string();
        let port_meta =
            (!container.ports.is_empty()).then(|| format_port_summary(&container.ports));
        let mono_meta = port_meta.clone().or_else(|| {
            (container.memory_bytes > 0).then(|| format_bytes_short(container.memory_bytes))
        });

        let mut details = vec![
            ("Stack".to_string(), stack_label.clone()),
            ("Image".to_string(), container.image.clone()),
            ("Status".to_string(), status_text.clone()),
        ];
        if running {
            details.push(("CPU".to_string(), format!("{:.1}%", container.cpu_percent)));
            if container.memory_bytes > 0 {
                details.push((
                    "Memory".to_string(),
                    format_bytes_short(container.memory_bytes),
                ));
            }
        }
        if let Some(ports) = &port_meta {
            details.push(("Ports".to_string(), ports.clone()));
        }
        if let Some(wd) = &container.compose_working_dir {
            details.push(("Working Dir".to_string(), wd.clone()));
        }
        let short_id = container
            .id
            .as_str()
            .get(..12)
            .unwrap_or(container.id.as_str())
            .to_string();
        details.push(("Container ID".to_string(), short_id));

        acc.push_compute(TopologyNode {
            id: compute_id.clone(),
            label: cname.to_string(),
            subtitle: format!("{stack_label} · {}", container.image),
            column: TopologyColumn::Compute,
            kind: TopologyNodeKind::Service,
            x: 0.0,
            y: 0.0,
            width: 244.0,
            height: 76.0,
            active: running,
            badge: Some(status_text.clone()),
            status_text,
            mono_meta,
            group_label: Some(stack_label),
            entity_id: Some(container.id.as_str().to_string()),
            details,
        });

        if !container.ports.is_empty() {
            let entry_id = format!("ingress:{cname}");
            let summary = format_port_summary(&container.ports);
            let mut ingress_details = vec![
                ("Target".to_string(), cname.to_string()),
                ("Bindings".to_string(), summary.clone()),
            ];
            for p in container.ports.iter().take(4) {
                let ip = p.host_ip.as_deref().unwrap_or("0.0.0.0");
                ingress_details.push((
                    p.protocol.to_ascii_uppercase(),
                    format!("{ip}:{} -> {}", p.host_port, p.container_port),
                ));
            }
            acc.push_entry(TopologyNode {
                id: entry_id.clone(),
                label: format!("Port {summary}"),
                subtitle: format!("Routes to {cname}"),
                column: TopologyColumn::Entry,
                kind: TopologyNodeKind::ExternalIngress,
                x: 0.0,
                y: 0.0,
                width: 212.0,
                height: 70.0,
                active: running,
                badge: Some("Port".to_string()),
                status_text: if running {
                    "Listening".to_string()
                } else {
                    "Inactive".to_string()
                },
                mono_meta: Some(summary.clone()),
                group_label: Some("Ingress".to_string()),
                entity_id: Some(container.id.as_str().to_string()),
                details: ingress_details,
            });
            acc.push_edge(entry_id, compute_id, summary);
        }
    }

    append_network_nodes(acc, snapshot, &container_lookup);
    append_volume_nodes(acc, snapshot, &container_lookup);
}

fn format_driver(driver: &NetworkDriver) -> String {
    match driver {
        NetworkDriver::Bridge => "bridge".to_string(),
        NetworkDriver::Host => "host".to_string(),
        NetworkDriver::None => "none".to_string(),
        NetworkDriver::Overlay => "overlay".to_string(),
        NetworkDriver::Macvlan => "macvlan".to_string(),
        NetworkDriver::Ipvlan => "ipvlan".to_string(),
        NetworkDriver::Custom(s) => s.clone(),
    }
}

fn append_network_nodes(
    acc: &mut GraphAccumulator,
    snapshot: &HostSnapshot,
    container_lookup: &HashMap<String, String>,
) {
    for network in &snapshot.networks {
        let net_id = format!("net:{}", network.name);
        let driver = format_driver(&network.driver);
        let subnet = network
            .ipam
            .first()
            .and_then(|i| i.subnet.as_ref())
            .cloned();
        let attached_count = network.attached.len();
        let mut details = vec![
            ("Driver".to_string(), driver.clone()),
            ("Scope".to_string(), network.scope.clone()),
            (
                "Internal".to_string(),
                if network.internal { "Yes" } else { "No" }.to_string(),
            ),
            (
                "Attached".to_string(),
                format!("{attached_count} containers"),
            ),
        ];
        if let Some(sub) = &subnet {
            details.push(("Subnet".to_string(), sub.clone()));
        }
        if let Some(gw) = network.ipam.first().and_then(|i| i.gateway.as_ref()) {
            details.push(("Gateway".to_string(), gw.clone()));
        }

        acc.push_infra(TopologyNode {
            id: net_id.clone(),
            label: network.name.clone(),
            subtitle: format!("{driver} · {attached_count} attached"),
            column: TopologyColumn::Infra,
            kind: TopologyNodeKind::Network,
            x: 0.0,
            y: 0.0,
            width: 220.0,
            height: 70.0,
            active: attached_count > 0,
            badge: Some("Network".to_string()),
            status_text: if attached_count > 0 {
                "Attached".to_string()
            } else {
                "Idle".to_string()
            },
            mono_meta: subnet,
            group_label: Some("Networks".to_string()),
            entity_id: Some(network.id.0.clone()),
            details,
        });

        for endpoint in &network.attached {
            let target_compute = container_lookup
                .get(&endpoint.container_id)
                .or_else(|| container_lookup.get(clean_container_name(&endpoint.container_name)));
            if let Some(svc_id) = target_compute {
                let edge_label = endpoint
                    .ipv4_address
                    .clone()
                    .unwrap_or_else(|| driver.clone());
                acc.push_edge(svc_id.clone(), net_id.clone(), edge_label);
            }
        }
    }
}

fn append_volume_nodes(
    acc: &mut GraphAccumulator,
    snapshot: &HostSnapshot,
    container_lookup: &HashMap<String, String>,
) {
    for volume in &snapshot.volumes {
        let vol_id = format!("vol:{}", volume.name);
        let attached_cnt = volume.attached_to.len();
        let size_str = volume.size_bytes.filter(|b| *b > 0).map(format_bytes_short);
        let mut details = vec![
            ("Driver".to_string(), volume.driver.clone()),
            ("Mountpoint".to_string(), volume.mountpoint.clone()),
            ("Mounts".to_string(), attached_cnt.to_string()),
        ];
        if let Some(sz) = &size_str {
            details.push(("Size".to_string(), sz.clone()));
        }
        if !volume.attached_to.is_empty() {
            details.push(("Attached To".to_string(), volume.attached_to.join(", ")));
        }

        acc.push_infra(TopologyNode {
            id: vol_id.clone(),
            label: volume.name.clone(),
            subtitle: format!("{} · {attached_cnt} mounts", volume.driver),
            column: TopologyColumn::Infra,
            kind: TopologyNodeKind::Volume,
            x: 0.0,
            y: 0.0,
            width: 220.0,
            height: 70.0,
            active: attached_cnt > 0,
            badge: Some("Volume".to_string()),
            status_text: if attached_cnt > 0 {
                "Mounted".to_string()
            } else {
                "Unused".to_string()
            },
            mono_meta: size_str,
            group_label: Some("Storage".to_string()),
            entity_id: Some(volume.name.clone()),
            details,
        });

        for attached in &volume.attached_to {
            let target_compute = container_lookup
                .get(attached)
                .or_else(|| container_lookup.get(clean_container_name(attached)));
            if let Some(svc_id) = target_compute {
                acc.push_edge(svc_id.clone(), vol_id.clone(), "mount");
            }
        }
    }
}

fn append_pods(acc: &mut GraphAccumulator, snapshot: &HostSnapshot, include_networks: bool) {
    let container_lookup = build_container_lookup(&snapshot.containers);

    for pod in &snapshot.pods {
        let pod_id = format!("pod:{}", pod.name);
        let is_running = pod.status.eq_ignore_ascii_case("running");
        let ns_summary = if pod.shared_namespaces.is_empty() {
            "shared net/ipc".to_string()
        } else {
            pod.shared_namespaces.join(" + ")
        };
        let mut details = vec![
            ("Status".to_string(), pod.status.clone()),
            ("Containers".to_string(), pod.container_count.to_string()),
            ("Namespaces".to_string(), ns_summary.clone()),
        ];
        if let Some(infra) = &pod.infra_id {
            details.push(("Infra ID".to_string(), infra.chars().take(12).collect()));
        }
        if !pod.ports.is_empty() {
            details.push(("Ports".to_string(), pod.ports.join(", ")));
        }

        acc.push_compute(TopologyNode {
            id: pod_id.clone(),
            label: pod.name.clone(),
            subtitle: format!("{} containers · {ns_summary}", pod.container_count),
            column: TopologyColumn::Compute,
            kind: TopologyNodeKind::Pod,
            x: 0.0,
            y: 0.0,
            width: 244.0,
            height: 76.0,
            active: is_running,
            badge: Some(pod.status.clone()),
            status_text: pod.status.clone(),
            mono_meta: Some(format!("{} ctr", pod.container_count)),
            group_label: Some("Podman Pods".to_string()),
            entity_id: Some(pod.id.0.clone()),
            details,
        });

        if !pod.ports.is_empty() {
            let entry_id = format!("pod-ingress:{}", pod.name);
            let port_label = pod.ports.first().cloned().unwrap_or_default();
            acc.push_entry(TopologyNode {
                id: entry_id.clone(),
                label: format!("Infra · {}", pod.name),
                subtitle: pod.ports.join(", "),
                column: TopologyColumn::Entry,
                kind: TopologyNodeKind::ExternalIngress,
                x: 0.0,
                y: 0.0,
                width: 212.0,
                height: 70.0,
                active: is_running,
                badge: Some("Pod Port".to_string()),
                status_text: if is_running {
                    "Listening".to_string()
                } else {
                    "Stopped".to_string()
                },
                mono_meta: Some(port_label.clone()),
                group_label: Some("Pod Ingress".to_string()),
                entity_id: Some(pod.id.0.clone()),
                details: vec![
                    ("Pod".to_string(), pod.name.clone()),
                    ("Ports".to_string(), pod.ports.join(", ")),
                ],
            });
            acc.push_edge(entry_id, pod_id.clone(), port_label);
        }

        // Link Pod to networks where its infra container or member containers are genuinely attached.
        for network in &snapshot.networks {
            let matched = network.attached.iter().find(|ep| {
                let ep_name = clean_container_name(&ep.container_name);
                pod.infra_id.as_deref().is_some_and(|infra| {
                    infra.starts_with(&ep.container_id) || ep.container_id.starts_with(infra)
                }) || ep_name.starts_with(&format!("{}-", pod.name))
                    || ep_name == pod.name
            });
            if let Some(ep) = matched {
                acc.push_edge(
                    pod_id.clone(),
                    format!("net:{}", network.name),
                    ep.ipv4_address
                        .clone()
                        .unwrap_or_else(|| "shared ns".to_string()),
                );
            }
        }
    }

    if include_networks {
        append_network_nodes(acc, snapshot, &container_lookup);
    }
}

fn format_quadlet_active(state: SystemdActiveState) -> &'static str {
    match state {
        SystemdActiveState::ActiveRunning => "Active (running)",
        SystemdActiveState::ActiveExited => "Active (exited)",
        SystemdActiveState::InactiveDead => "Inactive",
        SystemdActiveState::Failed => "Failed",
        SystemdActiveState::Unknown => "Unknown",
    }
}

fn format_quadlet_scope(scope: SystemdScope) -> &'static str {
    match scope {
        SystemdScope::UserRootless => "user (rootless)",
        SystemdScope::SystemRootful => "system (rootful)",
    }
}

fn append_quadlets(acc: &mut GraphAccumulator, snapshot: &HostSnapshot, include_triggers: bool) {
    let mut compute_ids_by_scope: Vec<(SystemdScope, String)> = Vec::new();
    let mut infra_units: Vec<(SystemdScope, String)> = Vec::new();

    for unit in &snapshot.quadlets {
        let unit_id = format!("quadlet:{}", unit.file_name);
        let active = matches!(unit.active_state, SystemdActiveState::ActiveRunning);
        let target_col = match unit.kind {
            QuadletKind::Network | QuadletKind::Volume => TopologyColumn::Infra,
            _ => TopologyColumn::Compute,
        };
        let kind = match unit.kind {
            QuadletKind::Network => TopologyNodeKind::Network,
            QuadletKind::Volume => TopologyNodeKind::Volume,
            _ => TopologyNodeKind::QuadletUnit,
        };
        let status_text = format_quadlet_active(unit.active_state).to_string();
        let scope_label = format_quadlet_scope(unit.scope);
        let mut details = vec![
            ("Unit File".to_string(), unit.file_name.clone()),
            ("Service".to_string(), unit.service_name.clone()),
            ("Kind".to_string(), format!("{:?}", unit.kind)),
            ("Scope".to_string(), scope_label.to_string()),
            ("State".to_string(), status_text.clone()),
        ];
        if let Some(pid) = unit.main_pid {
            details.push(("Main PID".to_string(), pid.to_string()));
        }
        if unit.needs_reload {
            details.push(("Systemd".to_string(), "daemon-reload required".to_string()));
        }

        let node = TopologyNode {
            id: unit_id.clone(),
            label: unit.file_name.clone(),
            subtitle: format!("{} · {scope_label}", unit.service_name),
            column: target_col,
            kind,
            x: 0.0,
            y: 0.0,
            width: if target_col == TopologyColumn::Compute {
                244.0
            } else {
                220.0
            },
            height: 74.0,
            active,
            badge: Some(format!("{:?}", unit.kind)),
            status_text,
            mono_meta: unit.main_pid.map(|p| format!("PID {p}")),
            group_label: Some("Systemd Quadlets".to_string()),
            entity_id: Some(unit.file_name.clone()),
            details,
        };

        if target_col == TopologyColumn::Compute {
            compute_ids_by_scope.push((unit.scope, unit_id.clone()));
            if include_triggers {
                let trigger_id = format!("systemd:{}", unit.service_name);
                let trigger_status = if unit.needs_reload {
                    "Reload pending"
                } else {
                    "Generated"
                };
                acc.push_entry(TopologyNode {
                    id: trigger_id.clone(),
                    label: unit.service_name.clone(),
                    subtitle: format!("systemd {scope_label}"),
                    column: TopologyColumn::Entry,
                    kind: TopologyNodeKind::ExternalIngress,
                    x: 0.0,
                    y: 0.0,
                    width: 212.0,
                    height: 70.0,
                    active,
                    badge: Some("systemd".to_string()),
                    status_text: trigger_status.to_string(),
                    mono_meta: Some(
                        scope_label
                            .split_whitespace()
                            .next()
                            .unwrap_or("user")
                            .to_string(),
                    ),
                    group_label: Some("Systemd Units".to_string()),
                    entity_id: Some(unit.service_name.clone()),
                    details: vec![
                        ("Service".to_string(), unit.service_name.clone()),
                        (
                            "Generator".to_string(),
                            "podman-systemd-generator".to_string(),
                        ),
                        ("Scope".to_string(), scope_label.to_string()),
                    ],
                });
                acc.push_edge(trigger_id, unit_id, "generates");
            }
            acc.push_compute(node);
        } else {
            infra_units.push((unit.scope, unit_id));
            acc.push_infra(node);
        }
    }

    // Link Quadlet compute units with infra units sharing the exact systemd scope.
    for (scope, infra_id) in &infra_units {
        if let Some((_, compute_id)) = compute_ids_by_scope.iter().find(|(cs, _)| cs == scope) {
            acc.push_edge(compute_id.clone(), infra_id.clone(), "Requires=");
        }
    }
}
