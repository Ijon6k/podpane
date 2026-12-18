pub mod builder;
pub mod layout;

use std::collections::HashSet;

use podpane_core::model::RuntimeKind;

pub use builder::build_topology_graph;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TopologyMode {
    #[default]
    Overview,
    Compose,
    Pod,
    Quadlet,
}

impl TopologyMode {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Overview => "Overview",
            Self::Compose => "Compose",
            Self::Pod => "Pods",
            Self::Quadlet => "Quadlets",
        }
    }

    pub const fn id_slug(self) -> &'static str {
        match self {
            Self::Overview => "overview",
            Self::Compose => "compose",
            Self::Pod => "pod",
            Self::Quadlet => "quadlet",
        }
    }
}

const DOCKER_MODES: [TopologyMode; 2] = [TopologyMode::Overview, TopologyMode::Compose];
const PODMAN_MODES: [TopologyMode; 4] = [
    TopologyMode::Overview,
    TopologyMode::Compose,
    TopologyMode::Pod,
    TopologyMode::Quadlet,
];

/// Returns the topology modes supported by the given container runtime.
pub fn available_topology_modes(runtime: RuntimeKind) -> &'static [TopologyMode] {
    match runtime {
        RuntimeKind::Docker => &DOCKER_MODES,
        RuntimeKind::PodmanRootless | RuntimeKind::PodmanRootful => &PODMAN_MODES,
    }
}

/// Checks whether a topology mode applies to the given container runtime.
pub fn is_mode_supported(mode: TopologyMode, runtime: RuntimeKind) -> bool {
    available_topology_modes(runtime).contains(&mode)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum TopologyColumn {
    Entry,
    Compute,
    Infra,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TopologyNodeKind {
    ExternalIngress,
    Service,
    Pod,
    QuadletUnit,
    Network,
    Volume,
}

impl TopologyNodeKind {
    pub const fn kind_label(self) -> &'static str {
        match self {
            Self::ExternalIngress => "Ingress",
            Self::Service => "Container",
            Self::Pod => "Pod",
            Self::QuadletUnit => "Quadlet",
            Self::Network => "Network",
            Self::Volume => "Volume",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TopologyGroupKind {
    Compose,
    Standalone,
    Pod,
    Quadlet,
    Unattached,
}

impl TopologyGroupKind {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Compose => "Compose",
            Self::Standalone => "Standalone",
            Self::Pod => "Pod",
            Self::Quadlet => "Quadlet",
            Self::Unattached => "Resources",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TopologyGroup {
    pub id: String,
    pub label: String,
    pub subtitle: String,
    pub kind: TopologyGroupKind,
    pub status_text: String,
    pub active: bool,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TopologyNode {
    pub id: String,
    pub label: String,
    pub subtitle: String,
    pub column: TopologyColumn,
    pub kind: TopologyNodeKind,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub active: bool,
    pub badge: Option<String>,
    pub status_text: String,
    pub mono_meta: Option<String>,
    pub group_label: Option<String>,
    pub group_id: Option<String>,
    pub entity_id: Option<String>,
    pub details: Vec<(String, String)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TopologyEdge {
    pub from_id: String,
    pub to_id: String,
    pub label: String,
    pub waypoints: Vec<(f32, f32)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TopologyLaneHeader {
    pub column: TopologyColumn,
    pub title: String,
    pub x: f32,
    pub y: f32,
    pub count: usize,
    pub group_id: Option<String>,
}

pub type IncidentEdgePair<'a> = (&'a TopologyEdge, &'a TopologyNode);

#[derive(Debug, Default)]
pub struct IncidentEdges<'a> {
    pub upstream: Vec<IncidentEdgePair<'a>>,
    pub downstream: Vec<IncidentEdgePair<'a>>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TopologyGraph {
    pub mode: TopologyMode,
    pub runtime: RuntimeKind,
    pub groups: Vec<TopologyGroup>,
    pub nodes: Vec<TopologyNode>,
    pub edges: Vec<TopologyEdge>,
    pub lanes: Vec<TopologyLaneHeader>,
}

impl TopologyGraph {
    pub fn connected_node_ids(&self, selected_id: &str) -> HashSet<String> {
        let mut connected = HashSet::new();
        connected.insert(selected_id.to_string());
        for edge in &self.edges {
            if edge.from_id == selected_id {
                connected.insert(edge.to_id.clone());
            } else if edge.to_id == selected_id {
                connected.insert(edge.from_id.clone());
            }
        }
        connected
    }

    pub fn node_by_id(&self, id: &str) -> Option<&TopologyNode> {
        self.nodes.iter().find(|n| n.id == id)
    }

    /// Returns upstream and downstream edges resolved to their peer nodes.
    pub fn incident_edges(&self, selected_id: &str) -> IncidentEdges<'_> {
        let mut result = IncidentEdges::default();
        for edge in &self.edges {
            if edge.to_id == selected_id
                && let Some(peer) = self.node_by_id(&edge.from_id)
            {
                result.upstream.push((edge, peer));
            } else if edge.from_id == selected_id
                && let Some(peer) = self.node_by_id(&edge.to_id)
            {
                result.downstream.push((edge, peer));
            }
        }
        result
    }

    pub fn canvas_bounds(&self) -> (f32, f32) {
        let max_group_x = self
            .groups
            .iter()
            .map(|g| g.x + g.width + 64.0)
            .fold(1040.0_f32, f32::max);
        let max_group_y = self
            .groups
            .iter()
            .map(|g| g.y + g.height + 64.0)
            .fold(520.0_f32, f32::max);
        let max_x = self
            .nodes
            .iter()
            .map(|n| n.x + n.width + 64.0)
            .fold(max_group_x, f32::max);
        let max_y = self
            .nodes
            .iter()
            .map(|n| n.y + n.height + 64.0)
            .fold(max_group_y, f32::max);
        (max_x, max_y)
    }
}

#[cfg(test)]
mod tests {
    use podpane_core::model::{
        AttachedEndpoint, ContainerId, ContainerState, ContainerSummary, HostId, HostStatus,
        HostTelemetry, LingerStatus, NetworkDriver, NetworkId, NetworkSummary, PodId, PodSummary,
        PortBinding, QuadletKind, QuadletUnit, RuntimeKind, SystemdActiveState, SystemdScope,
        VolumeSummary,
    };

    use super::*;
    use crate::manager::HostSnapshot;

    fn base_snapshot(runtime: RuntimeKind) -> HostSnapshot {
        HostSnapshot {
            host_id: HostId::new("test-host"),
            status: HostStatus::Connected { rtt_ms: Some(1) },
            runtime,
            runtime_version: None,
            containers: Vec::new(),
            images: Vec::new(),
            volumes: Vec::new(),
            networks: Vec::new(),
            pods: Vec::new(),
            quadlets: Vec::new(),
            linger_status: LingerStatus::Unknown,
            telemetry: HostTelemetry::default(),
            diagnostic: None,
            resolved_socket_path: None,
            storage_breakdown: Default::default(),
            top_processes: Vec::new(),
            engine_events: Vec::new(),
        }
    }

    #[test]
    fn available_modes_distinguish_docker_and_podman() {
        assert_eq!(
            available_topology_modes(RuntimeKind::Docker),
            &[TopologyMode::Overview, TopologyMode::Compose]
        );
        assert!(!is_mode_supported(TopologyMode::Pod, RuntimeKind::Docker));
        assert!(!is_mode_supported(
            TopologyMode::Quadlet,
            RuntimeKind::Docker
        ));
        assert_eq!(
            available_topology_modes(RuntimeKind::PodmanRootless),
            &[
                TopologyMode::Overview,
                TopologyMode::Compose,
                TopologyMode::Pod,
                TopologyMode::Quadlet
            ]
        );
        assert!(is_mode_supported(
            TopologyMode::Quadlet,
            RuntimeKind::PodmanRootful
        ));
    }

    #[test]
    fn network_and_volume_edges_match_by_id_or_name_with_orthogonal_waypoints() {
        let mut snap = base_snapshot(RuntimeKind::PodmanRootless);
        let mut api = ContainerSummary::new(
            ContainerId::new("deadbeef123456"),
            "/api-gw",
            "ghcr.io/podpane/api:1.0",
            ContainerState::Running,
        );
        api.stack = Some("core".to_string());
        api.ports.push(PortBinding::new(8080, 80, "tcp"));

        let mut net = NetworkSummary::new(
            NetworkId("n1".to_string()),
            "app_net",
            NetworkDriver::Bridge,
        );
        net.attached.push(AttachedEndpoint {
            container_id: "deadbeef123456".to_string(),
            container_name: "api-gw".to_string(),
            ipv4_address: Some("10.89.0.2".to_string()),
            ipv6_address: None,
            mac_address: None,
        });

        let mut vol = VolumeSummary::new("app_data", "local", "/var/lib/vol");
        vol.attached_to.push("/api-gw".to_string());

        let pod = PodSummary::new(PodId("p1".to_string()), "api-pod", "Running");
        let mut quad = QuadletUnit::new(
            "api.container",
            QuadletKind::Container,
            "api.service",
            SystemdScope::UserRootless,
        );
        quad.active_state = SystemdActiveState::ActiveRunning;

        snap.containers.push(api);
        snap.networks.push(net);
        snap.volumes.push(vol);
        snap.pods.push(pod);
        snap.quadlets.push(quad);

        let graph = build_topology_graph(TopologyMode::Overview, &snap);
        let connected = graph.connected_node_ids("svc:api-gw");
        assert!(connected.contains("ingress:api-gw"));
        assert!(connected.contains("net:app_net"));
        assert!(connected.contains("vol:app_data"));
        assert!(
            graph
                .nodes
                .iter()
                .any(|n| n.kind == TopologyNodeKind::Pod && n.label == "api-pod")
        );
        assert!(
            graph
                .nodes
                .iter()
                .any(|n| n.kind == TopologyNodeKind::QuadletUnit && n.label == "api.container")
        );

        for edge in &graph.edges {
            assert!(
                edge.waypoints.len() >= 2,
                "edge missing waypoints: {:?}",
                edge
            );
            for seg in edge.waypoints.windows(2) {
                let dx = (seg[1].0 - seg[0].0).abs();
                let dy = (seg[1].1 - seg[0].1).abs();
                assert!(
                    dx < 0.01 || dy < 0.01,
                    "edge segment is diagonal instead of orthogonal: {:?}",
                    seg
                );
            }
        }
    }

    #[test]
    fn large_graph_layout_is_deterministic_and_non_overlapping() {
        let mut snap = base_snapshot(RuntimeKind::Docker);
        for i in 0..80 {
            let mut c = ContainerSummary::new(
                ContainerId::new(format!("id-{i:03}")),
                format!("svc-{i:03}"),
                "alpine:3.20",
                if i % 2 == 0 {
                    ContainerState::Running
                } else {
                    ContainerState::Exited {
                        exit_code: 0,
                        oom_killed: false,
                    }
                },
            );
            c.stack = Some(format!("stack-{}", i % 5));
            if i % 3 == 0 {
                c.ports.push(PortBinding::new(8000 + i as u16, 80, "tcp"));
            }
            snap.containers.push(c);
        }

        let g1 = build_topology_graph(TopologyMode::Compose, &snap);
        let g2 = build_topology_graph(TopologyMode::Compose, &snap);
        assert_eq!(g1, g2);
        assert_eq!(
            g1.nodes
                .iter()
                .filter(|n| n.kind == TopologyNodeKind::Service)
                .count(),
            80
        );
        for col in [
            TopologyColumn::Entry,
            TopologyColumn::Compute,
            TopologyColumn::Infra,
        ] {
            let mut col_nodes: Vec<_> = g1.nodes.iter().filter(|n| n.column == col).collect();
            col_nodes.sort_by(|a, b| a.y.total_cmp(&b.y));
            for pair in col_nodes.windows(2) {
                assert!(pair[0].y + pair[0].height <= pair[1].y);
            }
        }
    }

    #[test]
    fn groups_isolate_compose_stacks_and_share_scoped_resources() {
        let mut snap = base_snapshot(RuntimeKind::Docker);
        let mut web = ContainerSummary::new(
            ContainerId::new("web1234567890"),
            "/web",
            "nginx:1.27",
            ContainerState::Running,
        );
        web.stack = Some("alpha".to_string());
        web.ports.push(PortBinding::new(8080, 80, "tcp"));
        let mut api = ContainerSummary::new(
            ContainerId::new("api1234567890"),
            "/api",
            "node:22",
            ContainerState::Running,
        );
        api.stack = Some("beta".to_string());
        let solo = ContainerSummary::new(
            ContainerId::new("solo1234567890"),
            "/scratch",
            "busybox:1.36",
            ContainerState::Exited {
                exit_code: 0,
                oom_killed: false,
            },
        );
        let mut shared = NetworkSummary::new(
            NetworkId("n-shared".to_string()),
            "shared",
            NetworkDriver::Bridge,
        );
        shared.attached = vec![
            AttachedEndpoint {
                container_id: "web1234567890".to_string(),
                container_name: "web".to_string(),
                ipv4_address: None,
                ipv6_address: None,
                mac_address: None,
            },
            AttachedEndpoint {
                container_id: "api1234567890".to_string(),
                container_name: "api".to_string(),
                ipv4_address: None,
                ipv6_address: None,
                mac_address: None,
            },
        ];
        let mut alpha_net = NetworkSummary::new(
            NetworkId("n-alpha".to_string()),
            "alpha_internal",
            NetworkDriver::Bridge,
        );
        alpha_net.attached.push(AttachedEndpoint {
            container_id: "web1234567890".to_string(),
            container_name: "web".to_string(),
            ipv4_address: None,
            ipv6_address: None,
            mac_address: None,
        });
        let mut volume = VolumeSummary::new("alpha_data", "local", "/var/lib/alpha");
        volume.attached_to.push("web".to_string());

        snap.containers.extend([web, api, solo]);
        snap.networks.extend([shared, alpha_net]);
        snap.volumes.push(volume);

        let graph = build_topology_graph(TopologyMode::Compose, &snap);
        let alpha = graph.groups.iter().find(|g| g.id == "stack:alpha").unwrap();
        let beta = graph.groups.iter().find(|g| g.id == "stack:beta").unwrap();
        assert_eq!(alpha.kind, TopologyGroupKind::Compose);
        assert_eq!(alpha.status_text, "1/1 running");
        assert!(beta.y + beta.height <= alpha.y || alpha.y + alpha.height <= beta.y);
        assert!(graph.groups.iter().any(|g| g.id == "standalone"));

        let web_node = graph.node_by_id("svc:web").unwrap();
        assert_eq!(web_node.group_id.as_deref(), Some("stack:alpha"));
        assert_eq!(
            graph.node_by_id("svc:api").unwrap().group_id.as_deref(),
            Some("stack:beta")
        );
        assert_eq!(
            graph
                .node_by_id("net:alpha_internal")
                .unwrap()
                .group_id
                .as_deref(),
            Some("stack:alpha")
        );
        for group_id in ["stack:alpha", "stack:beta"] {
            let scoped_id = format!("net:shared@{}", group_id.replace(':', "-"));
            assert!(graph.nodes.iter().any(|n| {
                n.id == scoped_id && n.group_id.as_deref() == Some(group_id) && n.label == "shared"
            }));
        }
    }

    #[test]
    fn pods_and_quadlets_show_their_own_units_and_triggers() {
        let mut snap = base_snapshot(RuntimeKind::PodmanRootless);
        let member = ContainerSummary::new(
            ContainerId::new("appweb123456"),
            "/app-web",
            "nginx:1.27",
            ContainerState::Running,
        );
        let outsider = ContainerSummary::new(
            ContainerId::new("other12345678"),
            "/other",
            "alpine:3.20",
            ContainerState::Running,
        );
        let mut pod = PodSummary::new(PodId("p-app".to_string()), "app", "Running");
        pod.container_count = 1;
        pod.container_names.push("app-web".to_string());
        let mut unit = QuadletUnit::new(
            "web.container",
            QuadletKind::Container,
            "web.service",
            SystemdScope::UserRootless,
        );
        unit.active_state = SystemdActiveState::ActiveRunning;
        let network_unit = QuadletUnit::new(
            "web.network",
            QuadletKind::Network,
            "web-network.service",
            SystemdScope::UserRootless,
        );
        snap.containers.extend([member, outsider]);
        snap.pods.push(pod);
        snap.quadlets.extend([unit, network_unit]);

        let pods = build_topology_graph(TopologyMode::Pod, &snap);
        assert!(
            pods.groups
                .iter()
                .any(|g| g.id == "pod-group:app" && g.kind == TopologyGroupKind::Pod)
        );
        let pod_node = pods.node_by_id("pod:app").unwrap();
        assert_eq!(pod_node.group_id.as_deref(), Some("pod-group:app"));
        assert!(
            pods.edges
                .iter()
                .any(|e| e.from_id == "pod:app" && e.to_id == "svc:app-web" && e.label == "member")
        );
        assert!(pods.node_by_id("svc:app-web").is_some());
        assert!(pods.node_by_id("svc:other").is_none());

        let quadlets = build_topology_graph(TopologyMode::Quadlet, &snap);
        assert!(
            quadlets
                .groups
                .iter()
                .any(|g| g.id == "quadlet-group:user" && g.kind == TopologyGroupKind::Quadlet)
        );
        assert!(quadlets.node_by_id("systemd:web.service").is_some());
        assert!(
            quadlets
                .edges
                .iter()
                .any(|e| e.from_id == "systemd:web.service"
                    && e.to_id == "quadlet:web.container"
                    && e.label == "generates")
        );
        assert!(
            quadlets
                .edges
                .iter()
                .any(|e| e.from_id == "quadlet:web.container"
                    && e.to_id == "quadlet:web.network"
                    && e.label == "Requires=")
        );
    }
}
