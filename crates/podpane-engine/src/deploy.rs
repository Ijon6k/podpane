use std::collections::{BTreeMap, HashSet};

use podpane_core::model::{
    ContainerState, PruneDryRunPlan, QuadletKind, RuntimeKind, SystemdActiveState,
};
use podpane_core::safety::{EngineOperation, WriteLockGuard};
use podpane_platform::ssh::{shell_escape, validate_identifier};

use crate::error::EngineError;
use crate::manager::HostSnapshot;

pub const MAX_ZIP_BYTES: u64 = 128 * 1024 * 1024;
pub const MAX_ZIP_FILES: usize = 10_000;
pub const MAX_EDITABLE_FILE_BYTES: usize = 512 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StaticRuntime {
    NginxAlpine,
    CaddyAlpine,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StaticSiteSpec {
    pub runtime: StaticRuntime,
    pub app_port: u16,
    pub spa_fallback: bool,
    pub gzip_enabled: bool,
}

impl Default for StaticSiteSpec {
    fn default() -> Self {
        Self {
            runtime: StaticRuntime::NginxAlpine,
            app_port: 8080,
            spa_fallback: true,
            gzip_enabled: true,
        }
    }
}

pub fn validate_zip_entry_path(raw: &str) -> Result<String, EngineError> {
    if raw.is_empty() {
        return Err(EngineError::InvalidInput(
            "zip entry path cannot be empty".to_string(),
        ));
    }
    if raw.contains('\0') {
        return Err(EngineError::InvalidInput(
            "zip entry path contains NUL byte".to_string(),
        ));
    }
    if raw.starts_with('/') || raw.starts_with('\\') {
        return Err(EngineError::InvalidInput(format!(
            "absolute zip entry path rejected: {raw}"
        )));
    }
    let bytes = raw.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        return Err(EngineError::InvalidInput(format!(
            "drive-prefixed zip entry path rejected: {raw}"
        )));
    }

    let normalized = raw.replace('\\', "/");
    let trimmed = normalized.trim_end_matches('/');
    if trimmed.is_empty() {
        return Err(EngineError::InvalidInput(
            "zip entry resolves to empty path".to_string(),
        ));
    }

    let mut clean_parts = Vec::new();
    for segment in trimmed.split('/') {
        if segment.is_empty() || segment == "." {
            continue;
        }
        if segment == ".." {
            return Err(EngineError::InvalidInput(format!(
                "path traversal in zip entry rejected: {raw}"
            )));
        }
        clean_parts.push(segment);
    }

    if clean_parts.is_empty() {
        return Err(EngineError::InvalidInput(format!(
            "zip entry contains no valid path segments: {raw}"
        )));
    }

    Ok(clean_parts.join("/"))
}

pub fn generate_static_dockerfile(spec: &StaticSiteSpec) -> String {
    let port = if spec.app_port == 0 {
        8080
    } else {
        spec.app_port
    };
    match spec.runtime {
        StaticRuntime::NginxAlpine => {
            let try_files = if spec.spa_fallback {
                "$uri $uri/ /index.html"
            } else {
                "$uri $uri/ =404"
            };
            let gzip_line = if spec.gzip_enabled {
                "gzip on; gzip_types text/plain text/css application/javascript application/json image/svg+xml;"
            } else {
                "gzip off;"
            };
            format!(
                "FROM nginx:1.27-alpine\n\
                 WORKDIR /usr/share/nginx/html\n\
                 COPY . /usr/share/nginx/html\n\
                 RUN printf 'server {{\\n  listen {port};\\n  server_name _;\\n  root /usr/share/nginx/html;\\n  index index.html;\\n  {gzip_line}\\n  location / {{\\n    try_files {try_files};\\n  }}\\n}}\\n' > /etc/nginx/conf.d/default.conf\n\
                 EXPOSE {port}\n\
                 CMD [\"nginx\", \"-g\", \"daemon off;\"]\n"
            )
        }
        StaticRuntime::CaddyAlpine => {
            let fallback = if spec.spa_fallback {
                "\\n  try_files {path} /index.html"
            } else {
                ""
            };
            let encode = if spec.gzip_enabled {
                "\\n  encode gzip zstd"
            } else {
                ""
            };
            format!(
                "FROM caddy:2-alpine\n\
                 WORKDIR /srv\n\
                 COPY . /srv\n\
                 RUN printf ':{port} {{\\n  root * /srv{encode}{fallback}\\n  file_server\\n}}\\n' > /etc/caddy/Caddyfile\n\
                 EXPOSE {port}\n\
                 CMD [\"caddy\", \"run\", \"--config\", \"/etc/caddy/Caddyfile\"]\n"
            )
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileEditability {
    Editable,
    TooLarge { size_bytes: usize, max_bytes: usize },
    BinaryOrInvalidUtf8,
}

pub fn check_stack_file_editable(bytes: &[u8]) -> FileEditability {
    if bytes.len() > MAX_EDITABLE_FILE_BYTES {
        return FileEditability::TooLarge {
            size_bytes: bytes.len(),
            max_bytes: MAX_EDITABLE_FILE_BYTES,
        };
    }
    if bytes.contains(&0) || std::str::from_utf8(bytes).is_err() {
        return FileEditability::BinaryOrInvalidUtf8;
    }
    FileEditability::Editable
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComposeAction {
    Up,
    Down,
    Pull,
    Ps,
    Restart,
    Build,
}

fn validate_remote_path(path: &str) -> Result<&str, EngineError> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Err(EngineError::InvalidInput(
            "remote path cannot be empty".to_string(),
        ));
    }
    if trimmed.chars().any(|c| c.is_control()) {
        return Err(EngineError::InvalidInput(
            "remote path contains control characters".to_string(),
        ));
    }
    Ok(trimmed)
}

pub fn validate_git_url(url: &str) -> Result<&str, EngineError> {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        return Err(EngineError::InvalidInput(
            "git repository URL cannot be empty".to_string(),
        ));
    }
    if trimmed.starts_with('-') || trimmed.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(EngineError::InvalidInput(
            "git repository URL contains invalid characters".to_string(),
        ));
    }
    let allowed = trimmed.starts_with("https://")
        || trimmed.starts_with("http://")
        || trimmed.starts_with("ssh://")
        || (trimmed.starts_with("git@") && trimmed.contains(':'));
    if !allowed {
        return Err(EngineError::InvalidInput(
            "git URL must use https://, http://, ssh://, or git@host:repo".to_string(),
        ));
    }
    Ok(trimmed)
}

pub fn validate_git_branch(branch: &str) -> Result<&str, EngineError> {
    let trimmed = branch.trim();
    if trimmed.is_empty() {
        return Err(EngineError::InvalidInput(
            "git branch cannot be empty".to_string(),
        ));
    }
    if trimmed.starts_with('-')
        || trimmed.contains("..")
        || trimmed
            .chars()
            .any(|c| !(c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-' | '/')))
    {
        return Err(EngineError::InvalidInput(format!(
            "invalid git branch name: {trimmed}"
        )));
    }
    Ok(trimmed)
}

fn compose_bin(runtime: RuntimeKind) -> &'static str {
    match runtime {
        RuntimeKind::PodmanRootful | RuntimeKind::PodmanRootless => "podman compose",
        RuntimeKind::Docker => "docker compose",
    }
}

pub fn build_compose_command(
    guard: WriteLockGuard,
    host_alias: &str,
    runtime: RuntimeKind,
    project_dir: &str,
    project_name: &str,
    action: ComposeAction,
) -> Result<String, EngineError> {
    let op = match action {
        ComposeAction::Ps => EngineOperation::ListResources,
        ComposeAction::Down => EngineOperation::ComposeDown,
        ComposeAction::Up | ComposeAction::Pull | ComposeAction::Restart | ComposeAction::Build => {
            EngineOperation::ComposeDeploy
        }
    };
    guard.authorize(host_alias, op)?;

    let dir = validate_remote_path(project_dir)?;
    let proj = project_name.trim();
    validate_identifier(proj).map_err(|e| EngineError::InvalidInput(e.to_string()))?;
    let bin = compose_bin(runtime);
    let sub = match action {
        ComposeAction::Up => "up -d --remove-orphans",
        ComposeAction::Down => "down",
        ComposeAction::Pull => "pull",
        ComposeAction::Ps => "ps --format json",
        ComposeAction::Restart => "restart",
        ComposeAction::Build => "build",
    };

    Ok(format!(
        "cd {} && {} -p {} {}",
        shell_escape(dir),
        bin,
        shell_escape(proj),
        sub
    ))
}

pub fn build_git_clone_command(
    guard: WriteLockGuard,
    host_alias: &str,
    repo_url: &str,
    branch: Option<&str>,
    target_dir: &str,
) -> Result<String, EngineError> {
    guard.authorize(host_alias, EngineOperation::GitPullRebuild)?;
    let url = validate_git_url(repo_url)?;
    let dir = validate_remote_path(target_dir)?;

    if let Some(b) = branch.filter(|s| !s.trim().is_empty()) {
        let valid_branch = validate_git_branch(b)?;
        Ok(format!(
            "git clone --branch {} --single-branch {} {}",
            shell_escape(valid_branch),
            shell_escape(url),
            shell_escape(dir)
        ))
    } else {
        Ok(format!(
            "git clone --single-branch {} {}",
            shell_escape(url),
            shell_escape(dir)
        ))
    }
}

pub fn build_git_pull_rebuild_command(
    guard: WriteLockGuard,
    host_alias: &str,
    runtime: RuntimeKind,
    repo_dir: &str,
    branch: Option<&str>,
    project_name: &str,
) -> Result<String, EngineError> {
    guard.authorize(host_alias, EngineOperation::GitPullRebuild)?;
    let dir = validate_remote_path(repo_dir)?;
    let proj = project_name.trim();
    validate_identifier(proj).map_err(|e| EngineError::InvalidInput(e.to_string()))?;
    let bin = compose_bin(runtime);

    let pull_part = if let Some(b) = branch.filter(|s| !s.trim().is_empty()) {
        let valid_branch = validate_git_branch(b)?;
        format!("git pull --ff-only origin {}", shell_escape(valid_branch))
    } else {
        "git pull --ff-only".to_string()
    };

    Ok(format!(
        "cd {} && {} && {} -p {} up -d --build",
        shell_escape(dir),
        pull_part,
        bin,
        shell_escape(proj)
    ))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PruneFilterOptions {
    pub dangling_images: bool,
    pub unused_images: bool,
    pub stopped_containers: bool,
    pub unused_volumes: bool,
    pub build_cache_bytes: u64,
}

impl Default for PruneFilterOptions {
    fn default() -> Self {
        Self {
            dangling_images: true,
            unused_images: false,
            stopped_containers: true,
            unused_volumes: false,
            build_cache_bytes: 0,
        }
    }
}

pub fn calculate_dry_run_prune(
    snapshot: &HostSnapshot,
    opts: PruneFilterOptions,
) -> PruneDryRunPlan {
    let mut plan = PruneDryRunPlan::default();
    let mut reclaimable = opts.build_cache_bytes;
    plan.build_cache_bytes = opts.build_cache_bytes;

    for image in &snapshot.images {
        let selected = (opts.unused_images && !image.in_use)
            || (opts.dangling_images && image.dangling && !image.in_use);
        if selected {
            let tag = if image.tag.is_empty() {
                image.repository.clone()
            } else {
                format!("{}:{}", image.repository, image.tag)
            };
            plan.target_images.push(tag);
            reclaimable = reclaimable.saturating_add(image.size_bytes);
        }
    }

    if opts.stopped_containers {
        for container in &snapshot.containers {
            if matches!(
                container.state,
                ContainerState::Exited { .. } | ContainerState::Dead | ContainerState::Created
            ) {
                plan.target_containers.push(container.name.clone());
            }
        }
    }

    if opts.unused_volumes {
        for volume in &snapshot.volumes {
            if volume.attached_to.is_empty() {
                plan.target_volumes.push(volume.name.clone());
                reclaimable = reclaimable.saturating_add(volume.size_bytes.unwrap_or(0));
            }
        }
    }

    plan.reclaimable_bytes = reclaimable;
    plan
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TopologyMode {
    Compose,
    Pod,
    Quadlet,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TopologyEdge {
    pub from_id: String,
    pub to_id: String,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TopologyGraph {
    pub mode: TopologyMode,
    pub nodes: Vec<TopologyNode>,
    pub edges: Vec<TopologyEdge>,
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

    pub fn canvas_bounds(&self) -> (f32, f32) {
        let max_x = self
            .nodes
            .iter()
            .map(|n| n.x + n.width + 64.0)
            .fold(1080.0_f32, f32::max);
        let max_y = self
            .nodes
            .iter()
            .map(|n| n.y + n.height + 64.0)
            .fold(520.0_f32, f32::max);
        (max_x, max_y)
    }
}

pub fn build_topology_graph(mode: TopologyMode, snapshot: &HostSnapshot) -> TopologyGraph {
    let mut entries: Vec<TopologyNode> = Vec::new();
    let mut computes: Vec<TopologyNode> = Vec::new();
    let mut infras: Vec<TopologyNode> = Vec::new();
    let mut edges: Vec<TopologyEdge> = Vec::new();

    match mode {
        TopologyMode::Compose => {
            let mut containers_by_name = BTreeMap::new();
            for container in &snapshot.containers {
                containers_by_name.insert(container.name.clone(), container);
                let compute_id = format!("svc:{}", container.name);
                let stack_label = container
                    .stack
                    .clone()
                    .unwrap_or_else(|| "standalone".to_string());
                computes.push(TopologyNode {
                    id: compute_id.clone(),
                    label: container.name.clone(),
                    subtitle: format!("{stack_label} · {}", container.image),
                    column: TopologyColumn::Compute,
                    kind: TopologyNodeKind::Service,
                    x: 396.0,
                    y: 0.0,
                    width: 248.0,
                    height: 82.0,
                    active: matches!(container.state, ContainerState::Running),
                    badge: Some(if matches!(container.state, ContainerState::Running) {
                        "Running".to_string()
                    } else {
                        "Stopped".to_string()
                    }),
                });

                if !container.ports.is_empty() {
                    let entry_id = format!("ingress:{}", container.name);
                    let port_summary = container
                        .ports
                        .iter()
                        .take(2)
                        .map(|p| format!("{}:{}", p.host_port, p.container_port))
                        .collect::<Vec<_>>()
                        .join(", ");
                    entries.push(TopologyNode {
                        id: entry_id.clone(),
                        label: format!("Ingress → {}", container.name),
                        subtitle: port_summary.clone(),
                        column: TopologyColumn::Entry,
                        kind: TopologyNodeKind::ExternalIngress,
                        x: 56.0,
                        y: 0.0,
                        width: 224.0,
                        height: 76.0,
                        active: matches!(container.state, ContainerState::Running),
                        badge: Some("Port".to_string()),
                    });
                    edges.push(TopologyEdge {
                        from_id: entry_id,
                        to_id: compute_id,
                        label: port_summary,
                    });
                }
            }

            for network in &snapshot.networks {
                let net_id = format!("net:{}", network.name);
                infras.push(TopologyNode {
                    id: net_id.clone(),
                    label: network.name.clone(),
                    subtitle: format!("{:?} · {} attached", network.driver, network.attached.len()),
                    column: TopologyColumn::Infra,
                    kind: TopologyNodeKind::Network,
                    x: 764.0,
                    y: 0.0,
                    width: 228.0,
                    height: 72.0,
                    active: !network.attached.is_empty(),
                    badge: Some("Network".to_string()),
                });
                for endpoint in &network.attached {
                    if containers_by_name.contains_key(&endpoint.container_name) {
                        edges.push(TopologyEdge {
                            from_id: format!("svc:{}", endpoint.container_name),
                            to_id: net_id.clone(),
                            label: endpoint
                                .ipv4_address
                                .clone()
                                .unwrap_or_else(|| network.name.clone()),
                        });
                    }
                }
            }

            for volume in &snapshot.volumes {
                let vol_id = format!("vol:{}", volume.name);
                infras.push(TopologyNode {
                    id: vol_id.clone(),
                    label: volume.name.clone(),
                    subtitle: format!("{} · {} mounts", volume.driver, volume.attached_to.len()),
                    column: TopologyColumn::Infra,
                    kind: TopologyNodeKind::Volume,
                    x: 764.0,
                    y: 0.0,
                    width: 228.0,
                    height: 72.0,
                    active: !volume.attached_to.is_empty(),
                    badge: Some("Volume".to_string()),
                });
                for attached in &volume.attached_to {
                    if containers_by_name.contains_key(attached) {
                        edges.push(TopologyEdge {
                            from_id: format!("svc:{attached}"),
                            to_id: vol_id.clone(),
                            label: "mount".to_string(),
                        });
                    }
                }
            }
        }
        TopologyMode::Pod => {
            for pod in &snapshot.pods {
                let pod_id = format!("pod:{}", pod.name);
                let is_running = pod.status.eq_ignore_ascii_case("running");
                computes.push(TopologyNode {
                    id: pod_id.clone(),
                    label: pod.name.clone(),
                    subtitle: format!(
                        "{} containers · {}",
                        pod.container_count,
                        pod.shared_namespaces.join("+")
                    ),
                    column: TopologyColumn::Compute,
                    kind: TopologyNodeKind::Pod,
                    x: 396.0,
                    y: 0.0,
                    width: 248.0,
                    height: 82.0,
                    active: is_running,
                    badge: Some(pod.status.clone()),
                });
                if !pod.ports.is_empty() {
                    let entry_id = format!("pod-ingress:{}", pod.name);
                    let port_label = pod.ports.join(", ");
                    entries.push(TopologyNode {
                        id: entry_id.clone(),
                        label: format!("Infra Proxy · {}", pod.name),
                        subtitle: port_label.clone(),
                        column: TopologyColumn::Entry,
                        kind: TopologyNodeKind::ExternalIngress,
                        x: 56.0,
                        y: 0.0,
                        width: 224.0,
                        height: 76.0,
                        active: is_running,
                        badge: Some("Pod Port".to_string()),
                    });
                    edges.push(TopologyEdge {
                        from_id: entry_id,
                        to_id: pod_id.clone(),
                        label: port_label,
                    });
                }
                if let Some(first_net) = snapshot.networks.first() {
                    edges.push(TopologyEdge {
                        from_id: pod_id,
                        to_id: format!("net:{}", first_net.name),
                        label: "shared ns".to_string(),
                    });
                }
            }
            for net in &snapshot.networks {
                infras.push(TopologyNode {
                    id: format!("net:{}", net.name),
                    label: net.name.clone(),
                    subtitle: format!("{:?}", net.driver),
                    column: TopologyColumn::Infra,
                    kind: TopologyNodeKind::Network,
                    x: 764.0,
                    y: 0.0,
                    width: 228.0,
                    height: 72.0,
                    active: true,
                    badge: Some("Network".to_string()),
                });
            }
        }
        TopologyMode::Quadlet => {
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
                let node = TopologyNode {
                    id: unit_id.clone(),
                    label: unit.file_name.clone(),
                    subtitle: format!("{} · {:?}", unit.service_name, unit.scope),
                    column: target_col,
                    kind,
                    x: if target_col == TopologyColumn::Compute {
                        396.0
                    } else {
                        764.0
                    },
                    y: 0.0,
                    width: if target_col == TopologyColumn::Compute {
                        248.0
                    } else {
                        228.0
                    },
                    height: 78.0,
                    active,
                    badge: Some(format!("{:?}", unit.kind)),
                };
                if target_col == TopologyColumn::Compute {
                    let trigger_id = format!("systemd:{}", unit.service_name);
                    entries.push(TopologyNode {
                        id: trigger_id.clone(),
                        label: unit.service_name.clone(),
                        subtitle: if unit.needs_reload {
                            "daemon-reload pending".to_string()
                        } else {
                            "systemd generator".to_string()
                        },
                        column: TopologyColumn::Entry,
                        kind: TopologyNodeKind::ExternalIngress,
                        x: 56.0,
                        y: 0.0,
                        width: 224.0,
                        height: 76.0,
                        active,
                        badge: Some("systemd".to_string()),
                    });
                    edges.push(TopologyEdge {
                        from_id: trigger_id,
                        to_id: unit_id,
                        label: "generates".to_string(),
                    });
                    computes.push(node);
                } else {
                    infras.push(node);
                }
            }
            if let Some(first_compute) = computes.first() {
                for infra in &infras {
                    edges.push(TopologyEdge {
                        from_id: first_compute.id.clone(),
                        to_id: infra.id.clone(),
                        label: "Requires=".to_string(),
                    });
                }
            }
        }
    }

    layout_column(&mut entries, 56.0);
    layout_column(&mut computes, 396.0);
    layout_column(&mut infras, 764.0);

    let mut nodes = Vec::with_capacity(entries.len() + computes.len() + infras.len());
    nodes.extend(entries);
    nodes.extend(computes);
    nodes.extend(infras);

    TopologyGraph { mode, nodes, edges }
}

fn layout_column(nodes: &mut [TopologyNode], x: f32) {
    let mut current_y = 48.0_f32;
    for node in nodes {
        node.x = x;
        node.y = current_y;
        current_y += node.height + 24.0;
    }
}
