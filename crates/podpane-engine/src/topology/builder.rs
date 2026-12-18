use std::collections::{BTreeMap, HashMap, HashSet};

use podpane_core::model::{
    ContainerState, ContainerSummary, NetworkDriver, NetworkSummary, PodSummary, PortBinding,
    QuadletKind, RuntimeKind, SystemdActiveState, SystemdScope, VolumeSummary,
};

use crate::manager::HostSnapshot;

use super::layout::apply_grouped_orthogonal_layout;
use super::{
    TopologyColumn, TopologyEdge, TopologyGraph, TopologyGroup, TopologyGroupKind, TopologyMode,
    TopologyNode, TopologyNodeKind,
};

struct GroupSpec {
    id: String,
    label: String,
    subtitle: String,
    kind: TopologyGroupKind,
    status_text: String,
    active: bool,
    containers: Vec<usize>,
    pods: Vec<usize>,
    quadlets: Vec<usize>,
}

struct GraphBuilder {
    groups: Vec<TopologyGroup>,
    nodes: Vec<TopologyNode>,
    edges: Vec<TopologyEdge>,
    seen_nodes: HashSet<String>,
    seen_edges: HashSet<(String, String)>,
}

impl GraphBuilder {
    fn new() -> Self {
        Self {
            groups: Vec::new(),
            nodes: Vec::new(),
            edges: Vec::new(),
            seen_nodes: HashSet::new(),
            seen_edges: HashSet::new(),
        }
    }

    fn add_group(&mut self, spec: &GroupSpec) {
        self.groups.push(TopologyGroup {
            id: spec.id.clone(),
            label: spec.label.clone(),
            subtitle: spec.subtitle.clone(),
            kind: spec.kind,
            status_text: spec.status_text.clone(),
            active: spec.active,
            x: 0.0,
            y: 0.0,
            width: 0.0,
            height: 0.0,
        });
    }

    fn push_node(&mut self, mut node: TopologyNode, group: &GroupSpec) {
        node.group_id = Some(group.id.clone());
        node.group_label = Some(group.label.clone());
        if self.seen_nodes.insert(node.id.clone()) {
            self.nodes.push(node);
        }
    }

    fn push_edge(&mut self, from_id: String, to_id: String, label: impl Into<String>) {
        if from_id == to_id {
            return;
        }
        if self.seen_edges.insert((from_id.clone(), to_id.clone())) {
            self.edges.push(TopologyEdge {
                from_id,
                to_id,
                label: label.into(),
                waypoints: Vec::new(),
            });
        }
    }
}

/// Builds a grouped, host-accurate topology graph for the requested mode and snapshot.
pub fn build_topology_graph(mode: TopologyMode, snapshot: &HostSnapshot) -> TopologyGraph {
    let is_podman = matches!(
        snapshot.runtime,
        RuntimeKind::PodmanRootless | RuntimeKind::PodmanRootful
    );
    let mut specs = build_group_specs(mode, snapshot, is_podman);
    let networks_by_group = collect_resource_users(&specs, snapshot, ResourceKind::Network);
    let volumes_by_group = collect_resource_users(&specs, snapshot, ResourceKind::Volume);

    // Unattached storage/network resources stay visible as a quiet resources group.
    if matches!(mode, TopologyMode::Overview | TopologyMode::Compose) {
        let has_unattached_network = snapshot
            .networks
            .iter()
            .enumerate()
            .any(|(i, n)| n.attached.is_empty() && !networks_by_group.contains_key(&i));
        let has_unattached_volume = snapshot
            .volumes
            .iter()
            .enumerate()
            .any(|(i, v)| v.attached_to.is_empty() && !volumes_by_group.contains_key(&i));
        if has_unattached_network || has_unattached_volume {
            specs.push(GroupSpec {
                id: "unattached".to_string(),
                label: "Unattached Resources".to_string(),
                subtitle: "Networks & volumes with no containers".to_string(),
                kind: TopologyGroupKind::Unattached,
                status_text: "Idle".to_string(),
                active: false,
                containers: Vec::new(),
                pods: Vec::new(),
                quadlets: Vec::new(),
            });
        }
    }

    let mut builder = GraphBuilder::new();
    for spec in &specs {
        builder.add_group(spec);
    }

    for spec in &specs {
        if spec.kind == TopologyGroupKind::Unattached {
            append_unattached_resources(
                &mut builder,
                spec,
                snapshot,
                &networks_by_group,
                &volumes_by_group,
            );
            continue;
        }
        if spec.kind == TopologyGroupKind::Quadlet {
            append_quadlet_group(&mut builder, spec, snapshot, mode);
            continue;
        }

        append_container_group(
            &mut builder,
            spec,
            snapshot,
            &networks_by_group,
            &volumes_by_group,
        );
    }

    apply_grouped_orthogonal_layout(
        mode,
        snapshot.runtime,
        builder.groups,
        builder.nodes,
        builder.edges,
    )
}

fn stack_name(container: &ContainerSummary) -> Option<&str> {
    container
        .stack
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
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

fn container_is_running(container: &ContainerSummary) -> bool {
    matches!(container.state, ContainerState::Running)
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

fn is_infra_container(pod: &PodSummary, container: &ContainerSummary) -> bool {
    let name = clean_container_name(&container.name);
    let infra_name = format!("{}-infra", pod.name);
    name == infra_name
        || pod.infra_id.as_deref().is_some_and(|infra| {
            !infra.is_empty()
                && (container.id.as_str().starts_with(infra)
                    || infra.starts_with(container.id.as_str()))
        })
}

fn pod_matches_container(pod: &PodSummary, container: &ContainerSummary) -> bool {
    if is_infra_container(pod, container) {
        return false;
    }
    let name = clean_container_name(&container.name);
    let listed = pod.container_names.iter().any(|member| {
        let member = clean_container_name(member);
        member == name
            || member == container.id.as_str()
            || (!container.id.as_str().is_empty() && container.id.as_str().starts_with(member))
    });
    if listed {
        return true;
    }
    if pod.container_names.is_empty() {
        name.starts_with(&format!("{}-", pod.name)) || name == pod.name
    } else {
        false
    }
}

fn pod_member_indices(pods: &[PodSummary], containers: &[ContainerSummary]) -> Vec<Vec<usize>> {
    let mut assigned = HashSet::new();
    let mut members = Vec::with_capacity(pods.len());
    for pod in pods {
        let mut pod_members = Vec::new();
        for (idx, container) in containers.iter().enumerate() {
            if stack_name(container).is_some()
                || assigned.contains(&idx)
                || !pod_matches_container(pod, container)
            {
                continue;
            }
            assigned.insert(idx);
            pod_members.push(idx);
        }
        members.push(pod_members);
    }
    members
}

fn build_group_specs(
    mode: TopologyMode,
    snapshot: &HostSnapshot,
    is_podman: bool,
) -> Vec<GroupSpec> {
    let pod_members = pod_member_indices(&snapshot.pods, &snapshot.containers);
    let mut assigned_to_pod = HashSet::new();
    for members in &pod_members {
        for &idx in members {
            assigned_to_pod.insert(idx);
        }
    }

    let mut specs = Vec::new();

    if matches!(mode, TopologyMode::Overview | TopologyMode::Compose) {
        let mut stacks: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        for (idx, container) in snapshot.containers.iter().enumerate() {
            if let Some(stack) = stack_name(container) {
                stacks.entry(stack.to_string()).or_default().push(idx);
            }
        }

        for (stack, indices) in stacks {
            let total = indices.len();
            let running = indices
                .iter()
                .filter(|&&idx| {
                    snapshot
                        .containers
                        .get(idx)
                        .is_some_and(container_is_running)
                })
                .count();
            let working_dir = indices
                .iter()
                .filter_map(|&idx| snapshot.containers.get(idx))
                .find_map(|c| c.compose_working_dir.clone());
            let subtitle = match working_dir {
                Some(dir) => format!("Compose project · {dir}"),
                None => "Compose project".to_string(),
            };
            specs.push(GroupSpec {
                id: format!("stack:{stack}"),
                label: stack,
                subtitle,
                kind: TopologyGroupKind::Compose,
                status_text: format!("{running}/{total} running"),
                active: running > 0,
                containers: indices,
                pods: Vec::new(),
                quadlets: Vec::new(),
            });
        }

        let standalone: Vec<usize> = snapshot
            .containers
            .iter()
            .enumerate()
            .filter(|(idx, container)| {
                stack_name(container).is_none() && !assigned_to_pod.contains(idx)
            })
            .map(|(idx, _)| idx)
            .collect();
        if !standalone.is_empty() {
            let total = standalone.len();
            let running = standalone
                .iter()
                .filter(|&&idx| {
                    snapshot
                        .containers
                        .get(idx)
                        .is_some_and(container_is_running)
                })
                .count();
            specs.push(GroupSpec {
                id: "standalone".to_string(),
                label: "Standalone Containers".to_string(),
                subtitle: "Not managed by Compose, Pods, or Quadlet".to_string(),
                kind: TopologyGroupKind::Standalone,
                status_text: format!("{running}/{total} running"),
                active: running > 0,
                containers: standalone,
                pods: Vec::new(),
                quadlets: Vec::new(),
            });
        }
    }

    if matches!(mode, TopologyMode::Overview | TopologyMode::Pod) {
        for (idx, pod) in snapshot.pods.iter().enumerate() {
            let members = pod_members.get(idx).cloned().unwrap_or_default();
            let ns = if pod.shared_namespaces.is_empty() {
                "net + ipc".to_string()
            } else {
                pod.shared_namespaces.join(" + ")
            };
            let active = pod.status.eq_ignore_ascii_case("running");
            specs.push(GroupSpec {
                id: format!("pod-group:{}", pod.name),
                label: pod.name.clone(),
                subtitle: format!("Pod · {} containers · {ns}", pod.container_count),
                kind: TopologyGroupKind::Pod,
                status_text: pod.status.clone(),
                active,
                containers: members,
                pods: vec![idx],
                quadlets: Vec::new(),
            });
        }
    }

    if is_podman && matches!(mode, TopologyMode::Overview | TopologyMode::Quadlet) {
        for scope in [SystemdScope::UserRootless, SystemdScope::SystemRootful] {
            let indices: Vec<usize> = snapshot
                .quadlets
                .iter()
                .enumerate()
                .filter(|(_, unit)| unit.scope == scope)
                .map(|(idx, _)| idx)
                .collect();
            if indices.is_empty() {
                continue;
            }
            let total = indices.len();
            let active = indices
                .iter()
                .filter(|&&idx| {
                    snapshot
                        .quadlets
                        .get(idx)
                        .is_some_and(|u| u.active_state == SystemdActiveState::ActiveRunning)
                })
                .count();
            let (slug, label, subtitle) = match scope {
                SystemdScope::UserRootless => (
                    "user",
                    "Quadlet · Rootless user",
                    "User systemd units generated from Quadlet files",
                ),
                SystemdScope::SystemRootful => (
                    "system",
                    "Quadlet · Rootful system",
                    "System systemd units generated from Quadlet files",
                ),
            };
            specs.push(GroupSpec {
                id: format!("quadlet-group:{slug}"),
                label: label.to_string(),
                subtitle: subtitle.to_string(),
                kind: TopologyGroupKind::Quadlet,
                status_text: format!("{active}/{total} active"),
                active: active > 0,
                containers: Vec::new(),
                pods: Vec::new(),
                quadlets: indices,
            });
        }
    }

    specs
}

#[derive(Clone, Copy)]
enum ResourceKind {
    Network,
    Volume,
}

fn endpoint_matches_container(
    endpoint_id: &str,
    endpoint_name: &str,
    container: &ContainerSummary,
) -> bool {
    let cname = clean_container_name(&container.name);
    let ename = clean_container_name(endpoint_name);
    let cid = container.id.as_str();
    let eid = endpoint_id.trim();
    cname == ename
        || (!eid.is_empty() && (cid == eid || cid.starts_with(eid) || eid.starts_with(cid)))
}

fn container_attached_to_volume(attached: &str, container: &ContainerSummary) -> bool {
    let cname = clean_container_name(&container.name);
    let attached = clean_container_name(attached.trim());
    let cid = container.id.as_str();
    attached == cname
        || (!attached.is_empty()
            && (cid == attached || cid.starts_with(attached) || attached.starts_with(cid)))
}

fn pod_owns_network(pod: &PodSummary, network: &NetworkSummary) -> bool {
    network.attached.iter().any(|ep| {
        let ename = clean_container_name(&ep.container_name);
        let eid = ep.container_id.trim();
        let infra_match = pod.infra_id.as_deref().is_some_and(|infra| {
            !infra.is_empty() && (eid == infra || infra.starts_with(eid) || eid.starts_with(infra))
        });
        infra_match
            || ename == format!("{}-infra", pod.name)
            || ename.starts_with(&format!("{}-", pod.name))
            || ename == pod.name
    })
}

fn pod_owns_volume(pod: &PodSummary, volume: &VolumeSummary) -> bool {
    volume.attached_to.iter().any(|attached| {
        let name = clean_container_name(attached.trim());
        name.starts_with(&format!("{}-", pod.name)) || name == pod.name
    })
}

fn spec_uses_network(spec: &GroupSpec, snapshot: &HostSnapshot, network: &NetworkSummary) -> bool {
    match spec.kind {
        TopologyGroupKind::Compose | TopologyGroupKind::Standalone => {
            spec.containers.iter().any(|&idx| {
                snapshot.containers.get(idx).is_some_and(|container| {
                    network.attached.iter().any(|ep| {
                        endpoint_matches_container(&ep.container_id, &ep.container_name, container)
                    })
                })
            })
        }
        TopologyGroupKind::Pod => {
            let pod_uses = spec.pods.iter().any(|&pidx| {
                snapshot
                    .pods
                    .get(pidx)
                    .is_some_and(|pod| pod_owns_network(pod, network))
            });
            pod_uses
                || spec.containers.iter().any(|&idx| {
                    snapshot.containers.get(idx).is_some_and(|container| {
                        network.attached.iter().any(|ep| {
                            endpoint_matches_container(
                                &ep.container_id,
                                &ep.container_name,
                                container,
                            )
                        })
                    })
                })
        }
        TopologyGroupKind::Quadlet | TopologyGroupKind::Unattached => false,
    }
}

fn spec_uses_volume(spec: &GroupSpec, snapshot: &HostSnapshot, volume: &VolumeSummary) -> bool {
    match spec.kind {
        TopologyGroupKind::Compose | TopologyGroupKind::Standalone => {
            spec.containers.iter().any(|&idx| {
                snapshot.containers.get(idx).is_some_and(|container| {
                    volume
                        .attached_to
                        .iter()
                        .any(|attached| container_attached_to_volume(attached, container))
                })
            })
        }
        TopologyGroupKind::Pod => {
            let pod_uses = spec.pods.iter().any(|&pidx| {
                snapshot
                    .pods
                    .get(pidx)
                    .is_some_and(|pod| pod_owns_volume(pod, volume))
            });
            pod_uses
                || spec.containers.iter().any(|&idx| {
                    snapshot.containers.get(idx).is_some_and(|container| {
                        volume
                            .attached_to
                            .iter()
                            .any(|attached| container_attached_to_volume(attached, container))
                    })
                })
        }
        TopologyGroupKind::Quadlet | TopologyGroupKind::Unattached => false,
    }
}

/// Maps resource index -> names of every group that uses it.
fn collect_resource_users(
    specs: &[GroupSpec],
    snapshot: &HostSnapshot,
    kind: ResourceKind,
) -> HashMap<usize, Vec<String>> {
    let mut users: HashMap<usize, Vec<String>> = HashMap::new();
    for spec in specs {
        if spec.kind == TopologyGroupKind::Unattached || spec.kind == TopologyGroupKind::Quadlet {
            continue;
        }
        match kind {
            ResourceKind::Network => {
                for (idx, network) in snapshot.networks.iter().enumerate() {
                    if spec_uses_network(spec, snapshot, network) {
                        users.entry(idx).or_default().push(spec.id.clone());
                    }
                }
            }
            ResourceKind::Volume => {
                for (idx, volume) in snapshot.volumes.iter().enumerate() {
                    if spec_uses_volume(spec, snapshot, volume) {
                        users.entry(idx).or_default().push(spec.id.clone());
                    }
                }
            }
        }
    }
    users
}

fn resource_node_id(name: &str, namespace: &str) -> String {
    format!("{namespace}:{name}")
}

fn shared_resource_id(base: &str, name: &str, group_id: &str, users: &[String]) -> String {
    if users.len() <= 1 {
        return format!("{base}:{name}");
    }
    format!("{base}:{name}@{}", group_id.replace(':', "-"))
}

fn container_service_node(
    container: &ContainerSummary,
    spec: &GroupSpec,
    active: bool,
    status_text: String,
) -> TopologyNode {
    let cname = clean_container_name(&container.name);
    let stack_label = container
        .stack
        .clone()
        .unwrap_or_else(|| "Standalone".to_string());
    let port_meta = (!container.ports.is_empty()).then(|| format_port_summary(&container.ports));
    let mono_meta = port_meta.clone().or_else(|| {
        (container.memory_bytes > 0).then(|| format_bytes_short(container.memory_bytes))
    });

    let mut details = Vec::new();
    if spec.kind == TopologyGroupKind::Pod {
        details.push(("Pod".to_string(), spec.label.clone()));
    } else {
        details.push(("Stack".to_string(), stack_label));
    }
    details.push(("Image".to_string(), container.image.clone()));
    details.push(("Status".to_string(), status_text.clone()));
    if active {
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

    TopologyNode {
        id: format!("svc:{cname}"),
        label: cname.to_string(),
        subtitle: container.image.clone(),
        column: TopologyColumn::Compute,
        kind: TopologyNodeKind::Service,
        x: 0.0,
        y: 0.0,
        width: 244.0,
        height: 72.0,
        active,
        badge: Some(status_text.clone()),
        status_text,
        mono_meta,
        group_label: Some(spec.label.clone()),
        group_id: Some(spec.id.clone()),
        entity_id: Some(container.id.as_str().to_string()),
        details,
    }
}

fn append_container_group(
    builder: &mut GraphBuilder,
    spec: &GroupSpec,
    snapshot: &HostSnapshot,
    networks_by_group: &HashMap<usize, Vec<String>>,
    volumes_by_group: &HashMap<usize, Vec<String>>,
) {
    let pod = spec.pods.first().and_then(|&idx| snapshot.pods.get(idx));
    let is_pod_group = spec.kind == TopologyGroupKind::Pod;
    let pod_node_id = pod.map(|p| format!("pod:{}", p.name));

    if let Some(pod) = pod {
        let active = pod.status.eq_ignore_ascii_case("running");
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
        if !pod.container_names.is_empty() {
            details.push(("Members".to_string(), pod.container_names.join(", ")));
        }
        let pod_id = pod_node_id
            .clone()
            .unwrap_or_else(|| format!("pod:{}", pod.name));
        let pod_node = TopologyNode {
            id: pod_id.clone(),
            label: pod.name.clone(),
            subtitle: format!("Pod · {} ctr · {ns_summary}", pod.container_count),
            column: TopologyColumn::Compute,
            kind: TopologyNodeKind::Pod,
            x: 0.0,
            y: 0.0,
            width: 244.0,
            height: 76.0,
            active,
            badge: Some(pod.status.clone()),
            status_text: pod.status.clone(),
            mono_meta: Some(format!("{} ctr", pod.container_count)),
            group_label: Some(spec.label.clone()),
            group_id: Some(spec.id.clone()),
            entity_id: Some(pod.id.0.clone()),
            details,
        };
        builder.push_node(pod_node, spec);

        if !pod.ports.is_empty() {
            let entry_id = format!("pod-ingress:{}", pod.name);
            let port_label = pod.ports.first().cloned().unwrap_or_default();
            builder.push_node(
                TopologyNode {
                    id: entry_id.clone(),
                    label: format!("Port {}", pod.ports.join(", ")),
                    subtitle: format!("Pod ingress · {}", pod.name),
                    column: TopologyColumn::Entry,
                    kind: TopologyNodeKind::ExternalIngress,
                    x: 0.0,
                    y: 0.0,
                    width: 212.0,
                    height: 68.0,
                    active,
                    badge: Some("Pod Port".to_string()),
                    status_text: if active {
                        "Listening".to_string()
                    } else {
                        "Stopped".to_string()
                    },
                    mono_meta: Some(port_label.clone()),
                    group_label: Some(spec.label.clone()),
                    group_id: Some(spec.id.clone()),
                    entity_id: Some(pod.id.0.clone()),
                    details: vec![
                        ("Pod".to_string(), pod.name.clone()),
                        ("Ports".to_string(), pod.ports.join(", ")),
                    ],
                },
                spec,
            );
            builder.push_edge(entry_id, pod_id, port_label);
        }
    }

    for (pos, &idx) in spec.containers.iter().enumerate() {
        let Some(container) = snapshot.containers.get(idx) else {
            continue;
        };
        let cname = clean_container_name(&container.name);
        let running = container_is_running(container);
        let status_text = container_state_label(&container.state).to_string();
        let compute_id = format!("svc:{cname}");
        let node = container_service_node(container, spec, running, status_text);
        builder.push_node(node, spec);

        if is_pod_group {
            if let Some(pod_id) = &pod_node_id {
                builder.push_edge(pod_id.clone(), compute_id, "member");
            }
            // The pod node anchors shared storage edges; members stay visually attached to the pod.
            let _ = pos;
        } else if !container.ports.is_empty() {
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
            builder.push_node(
                TopologyNode {
                    id: entry_id.clone(),
                    label: format!("Port {summary}"),
                    subtitle: format!("Routes to {cname}"),
                    column: TopologyColumn::Entry,
                    kind: TopologyNodeKind::ExternalIngress,
                    x: 0.0,
                    y: 0.0,
                    width: 212.0,
                    height: 68.0,
                    active: running,
                    badge: Some("Port".to_string()),
                    status_text: if running {
                        "Listening".to_string()
                    } else {
                        "Inactive".to_string()
                    },
                    mono_meta: Some(summary.clone()),
                    group_label: Some(spec.label.clone()),
                    group_id: Some(spec.id.clone()),
                    entity_id: Some(container.id.as_str().to_string()),
                    details: ingress_details,
                },
                spec,
            );
            builder.push_edge(entry_id, compute_id, summary);
        }
    }

    // Networks used by this group, shown inside the same Compose/Pod/Standalone cluster.
    for (nidx, network) in snapshot.networks.iter().enumerate() {
        let Some(users) = networks_by_group.get(&nidx) else {
            continue;
        };
        if !users.iter().any(|u| u == &spec.id) {
            continue;
        }
        let shared = users.len() > 1;
        let node_id = if shared {
            shared_resource_id("net", &network.name, &spec.id, users)
        } else {
            resource_node_id(&network.name, "net")
        };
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
        if shared {
            details.push(("Shared by".to_string(), format!("{} groups", users.len())));
        }
        builder.push_node(
            TopologyNode {
                id: node_id.clone(),
                label: network.name.clone(),
                subtitle: format!("{driver} · {attached_count} attached"),
                column: TopologyColumn::Infra,
                kind: TopologyNodeKind::Network,
                x: 0.0,
                y: 0.0,
                width: 220.0,
                height: 68.0,
                active: attached_count > 0,
                badge: Some(if shared {
                    "Shared network".to_string()
                } else {
                    "Network".to_string()
                }),
                status_text: if attached_count > 0 {
                    "Attached".to_string()
                } else {
                    "Idle".to_string()
                },
                mono_meta: subnet,
                group_label: Some(spec.label.clone()),
                group_id: Some(spec.id.clone()),
                entity_id: Some(network.id.0.clone()),
                details,
            },
            spec,
        );

        if is_pod_group {
            if let Some(pod_id) = &pod_node_id {
                builder.push_edge(pod_id.clone(), node_id, "shared net");
            }
            continue;
        }

        for &cidx in &spec.containers {
            let Some(container) = snapshot.containers.get(cidx) else {
                continue;
            };
            let cname = clean_container_name(&container.name);
            for endpoint in &network.attached {
                if endpoint_matches_container(
                    &endpoint.container_id,
                    &endpoint.container_name,
                    container,
                ) {
                    let label = endpoint
                        .ipv4_address
                        .clone()
                        .unwrap_or_else(|| driver.clone());
                    builder.push_edge(format!("svc:{cname}"), node_id.clone(), label);
                }
            }
        }
    }

    for (vidx, volume) in snapshot.volumes.iter().enumerate() {
        let Some(users) = volumes_by_group.get(&vidx) else {
            continue;
        };
        if !users.iter().any(|u| u == &spec.id) {
            continue;
        }
        let shared = users.len() > 1;
        let node_id = if shared {
            shared_resource_id("vol", &volume.name, &spec.id, users)
        } else {
            resource_node_id(&volume.name, "vol")
        };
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
        if shared {
            details.push(("Shared by".to_string(), format!("{} groups", users.len())));
        }
        builder.push_node(
            TopologyNode {
                id: node_id.clone(),
                label: volume.name.clone(),
                subtitle: format!("{} · {attached_cnt} mounts", volume.driver),
                column: TopologyColumn::Infra,
                kind: TopologyNodeKind::Volume,
                x: 0.0,
                y: 0.0,
                width: 220.0,
                height: 68.0,
                active: attached_cnt > 0,
                badge: Some(if shared {
                    "Shared volume".to_string()
                } else {
                    "Volume".to_string()
                }),
                status_text: if attached_cnt > 0 {
                    "Mounted".to_string()
                } else {
                    "Unused".to_string()
                },
                mono_meta: size_str,
                group_label: Some(spec.label.clone()),
                group_id: Some(spec.id.clone()),
                entity_id: Some(volume.name.clone()),
                details,
            },
            spec,
        );

        if is_pod_group {
            if let Some(pod_id) = &pod_node_id {
                builder.push_edge(pod_id.clone(), node_id, "mount");
            }
            continue;
        }
        for &cidx in &spec.containers {
            let Some(container) = snapshot.containers.get(cidx) else {
                continue;
            };
            if volume
                .attached_to
                .iter()
                .any(|attached| container_attached_to_volume(attached, container))
            {
                let cname = clean_container_name(&container.name);
                builder.push_edge(format!("svc:{cname}"), node_id.clone(), "mount");
            }
        }
    }
}

fn append_unattached_resources(
    builder: &mut GraphBuilder,
    spec: &GroupSpec,
    snapshot: &HostSnapshot,
    networks_by_group: &HashMap<usize, Vec<String>>,
    volumes_by_group: &HashMap<usize, Vec<String>>,
) {
    for (idx, network) in snapshot.networks.iter().enumerate() {
        if !network.attached.is_empty() || networks_by_group.contains_key(&idx) {
            continue;
        }
        let driver = format_driver(&network.driver);
        let subnet = network
            .ipam
            .first()
            .and_then(|i| i.subnet.as_ref())
            .cloned();
        builder.push_node(
            TopologyNode {
                id: format!("net:{}", network.name),
                label: network.name.clone(),
                subtitle: format!("{driver} · unattached"),
                column: TopologyColumn::Infra,
                kind: TopologyNodeKind::Network,
                x: 0.0,
                y: 0.0,
                width: 220.0,
                height: 68.0,
                active: false,
                badge: Some("Unused network".to_string()),
                status_text: "Idle".to_string(),
                mono_meta: subnet,
                group_label: Some(spec.label.clone()),
                group_id: Some(spec.id.clone()),
                entity_id: Some(network.id.0.clone()),
                details: vec![
                    ("Driver".to_string(), driver),
                    ("Scope".to_string(), network.scope.clone()),
                    ("Attached".to_string(), "0 containers".to_string()),
                ],
            },
            spec,
        );
    }

    for (idx, volume) in snapshot.volumes.iter().enumerate() {
        if !volume.attached_to.is_empty() || volumes_by_group.contains_key(&idx) {
            continue;
        }
        let size_str = volume.size_bytes.filter(|b| *b > 0).map(format_bytes_short);
        let mut details = vec![
            ("Driver".to_string(), volume.driver.clone()),
            ("Mountpoint".to_string(), volume.mountpoint.clone()),
            ("Mounts".to_string(), "0".to_string()),
        ];
        if let Some(sz) = &size_str {
            details.push(("Size".to_string(), sz.clone()));
        }
        builder.push_node(
            TopologyNode {
                id: format!("vol:{}", volume.name),
                label: volume.name.clone(),
                subtitle: format!("{} · unused", volume.driver),
                column: TopologyColumn::Infra,
                kind: TopologyNodeKind::Volume,
                x: 0.0,
                y: 0.0,
                width: 220.0,
                height: 68.0,
                active: false,
                badge: Some("Unused volume".to_string()),
                status_text: "Unused".to_string(),
                mono_meta: size_str,
                group_label: Some(spec.label.clone()),
                group_id: Some(spec.id.clone()),
                entity_id: Some(volume.name.clone()),
                details,
            },
            spec,
        );
    }
}

fn quadlet_stem(file_name: &str) -> &str {
    file_name
        .rsplit_once('.')
        .map(|(stem, _)| stem)
        .unwrap_or(file_name)
}

fn append_quadlet_group(
    builder: &mut GraphBuilder,
    spec: &GroupSpec,
    snapshot: &HostSnapshot,
    mode: TopologyMode,
) {
    let include_triggers = true;
    for &idx in &spec.quadlets {
        let Some(unit) = snapshot.quadlets.get(idx) else {
            continue;
        };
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

        builder.push_node(
            TopologyNode {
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
                height: 72.0,
                active,
                badge: Some(format!("{:?}", unit.kind)),
                status_text,
                mono_meta: unit.main_pid.map(|p| format!("PID {p}")),
                group_label: Some(spec.label.clone()),
                group_id: Some(spec.id.clone()),
                entity_id: Some(unit.file_name.clone()),
                details,
            },
            spec,
        );

        if target_col == TopologyColumn::Compute
            && include_triggers
            && mode == TopologyMode::Quadlet
        {
            let trigger_id = format!("systemd:{}", unit.service_name);
            let trigger_status = if unit.needs_reload {
                "Reload pending"
            } else {
                "Generated"
            };
            builder.push_node(
                TopologyNode {
                    id: trigger_id.clone(),
                    label: unit.service_name.clone(),
                    subtitle: format!("systemd {scope_label}"),
                    column: TopologyColumn::Entry,
                    kind: TopologyNodeKind::ExternalIngress,
                    x: 0.0,
                    y: 0.0,
                    width: 212.0,
                    height: 68.0,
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
                    group_label: Some(spec.label.clone()),
                    group_id: Some(spec.id.clone()),
                    entity_id: Some(unit.service_name.clone()),
                    details: vec![
                        ("Service".to_string(), unit.service_name.clone()),
                        (
                            "Generator".to_string(),
                            "podman-systemd-generator".to_string(),
                        ),
                        ("Scope".to_string(), scope_label.to_string()),
                    ],
                },
                spec,
            );
            builder.push_edge(trigger_id, unit_id.clone(), "generates");
        }

        if matches!(unit.kind, QuadletKind::Network | QuadletKind::Volume) {
            let stem = quadlet_stem(&unit.file_name);
            for &cindex in &spec.quadlets {
                let Some(compute) = snapshot.quadlets.get(cindex) else {
                    continue;
                };
                if matches!(compute.kind, QuadletKind::Network | QuadletKind::Volume) {
                    continue;
                }
                if quadlet_stem(&compute.file_name) == stem {
                    builder.push_edge(
                        format!("quadlet:{}", compute.file_name),
                        unit_id.clone(),
                        "Requires=",
                    );
                }
            }
        }
    }
}
