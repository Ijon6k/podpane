//! Plain data model for the shell. Only `SharedString` leaks in from GPUI so
//! the domain stays easy to feed from `wsl.exe` / `podman` / `docker`.

use gpui_kit::SharedString;

// ---------------------------------------------------------------------------
// Navigation
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Route {
    Containers,
    Images,
    Pods,
    Monitoring,
    Deploy,
    Backups,
    Maintenance,
    Settings,
}

impl Route {
    pub fn title(self) -> &'static str {
        match self {
            Route::Containers => "Containers",
            Route::Images => "Images",
            Route::Pods => "Pods & Quadlets",
            Route::Monitoring => "Monitoring",
            Route::Deploy => "Create container",
            Route::Backups => "Backups",
            Route::Maintenance => "Maintenance",
            Route::Settings => "Settings",
        }
    }

    pub fn shows_engine_badge(self) -> bool {
        matches!(self, Route::Containers | Route::Deploy | Route::Maintenance)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ContainerViewMode {
    List,
    Grid,
    Stacks,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ContainerFilter {
    All,
    Running,
    Stopped,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DeployTab {
    Single,
    Compose,
    Folder,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DeployMode {
    Guided,
    PasteCli,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RestartPolicy {
    No,
    Always,
    UnlessStopped,
    OnFailure,
}

impl RestartPolicy {
    pub fn label(self) -> &'static str {
        match self {
            RestartPolicy::No => "No",
            RestartPolicy::Always => "Always",
            RestartPolicy::UnlessStopped => "Unless stopped",
            RestartPolicy::OnFailure => "On failure",
        }
    }

    pub fn arg(self, engine: EngineKind) -> &'static str {
        match (self, engine) {
            (RestartPolicy::No, _) => "no",
            (RestartPolicy::Always, _) => "always",
            (RestartPolicy::UnlessStopped, _) => "unless-stopped",
            (RestartPolicy::OnFailure, _) => "on-failure",
        }
    }
}

// ---------------------------------------------------------------------------
// Workspaces & engines
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WorkspaceKind {
    Wsl,
    Local,
}

#[derive(Clone, Debug)]
pub struct Workspace {
    pub label: SharedString,
    pub kind: WorkspaceKind,
    /// Distro name for WSL targets (`None` for local host).
    pub distro: Option<String>,
    pub running: bool,
    pub podman_version: Option<String>,
    pub docker_version: Option<String>,
}

impl Workspace {
    pub fn kind_label(&self) -> &'static str {
        match self.kind {
            WorkspaceKind::Wsl => "WSL",
            WorkspaceKind::Local => "Host",
        }
    }

    pub fn version(&self, engine: EngineKind) -> Option<&str> {
        match engine {
            EngineKind::Podman => self.podman_version.as_deref(),
            EngineKind::Docker => self.docker_version.as_deref(),
        }
    }

    pub fn has_engine(&self) -> bool {
        self.podman_version.is_some() || self.docker_version.is_some()
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EngineKind {
    Podman,
    Docker,
}

impl EngineKind {
    pub fn binary(self) -> &'static str {
        match self {
            EngineKind::Podman => "podman",
            EngineKind::Docker => "docker",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            EngineKind::Podman => "Podman",
            EngineKind::Docker => "Docker",
        }
    }

    pub fn toggled(self) -> Self {
        match self {
            EngineKind::Podman => EngineKind::Docker,
            EngineKind::Docker => EngineKind::Podman,
        }
    }
}

// ---------------------------------------------------------------------------
// Containers
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ContainerStatus {
    Running,
    Stopped,
}

impl ContainerStatus {
    pub fn is_running(self) -> bool {
        matches!(self, ContainerStatus::Running)
    }

    pub fn label(self) -> &'static str {
        match self {
            ContainerStatus::Running => "Running",
            ContainerStatus::Stopped => "Stopped",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Container {
    pub id: String,
    pub name: SharedString,
    pub image: SharedString,
    pub status: ContainerStatus,
    pub port: SharedString,
    pub cpu: SharedString,
    pub memory: SharedString,
    pub uptime: SharedString,
    pub mem_detail: SharedString,
    pub net_io: SharedString,
    pub block_io: SharedString,
}

impl Container {
    pub fn is_running(&self) -> bool {
        self.status.is_running()
    }

    /// First segment of the container name, used by the "Stacks" view.
    pub fn stack(&self) -> SharedString {
        let name = self.name.as_ref();
        name.split('-').next().unwrap_or(name).into()
    }
}

// ---------------------------------------------------------------------------
// Images
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ImageFilter {
    All,
    Dangling,
}

#[derive(Clone, Debug)]
pub struct ImageInfo {
    pub id: SharedString,
    /// `repo:tag`, or `<none>` for dangling images.
    pub reference: SharedString,
    pub extra_tags: usize,
    pub size: SharedString,
    pub size_bytes: u64,
    pub created: SharedString,
    pub dangling: bool,
}

impl ImageInfo {
    pub fn short_id(&self) -> &str {
        let id = self.id.as_ref();
        id.get(..12).unwrap_or(id)
    }
}

// ---------------------------------------------------------------------------
// System metrics (illustrative dashboard data)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct SystemMetrics {
    pub cores: u32,
    pub cpu_percent: f32,
    pub cpu_per_core: f32,
    pub cpu_history: Vec<f32>,

    pub mem_total_gb: f32,
    pub mem_host_gb: f32,
    pub mem_engine_gb: f32,
    pub mem_free_gb: f32,
    pub mem_host_history: Vec<f32>,
    pub mem_engine_history: Vec<f32>,

    pub disk_total_gb: f32,
    pub disk_host_gb: f32,
    pub disk_engine_gb: f32,
    pub disk_free_gb: f32,

    pub workloads_running: usize,
    pub workloads_total: usize,
    pub workloads_uptime: &'static str,
}

impl SystemMetrics {
    pub fn mem_used_gb(&self) -> f32 {
        self.mem_host_gb + self.mem_engine_gb
    }

    pub fn disk_used_gb(&self) -> f32 {
        self.disk_total_gb - self.disk_free_gb
    }

    pub fn stopped(&self) -> usize {
        self.workloads_total.saturating_sub(self.workloads_running)
    }
}

impl Default for SystemMetrics {
    fn default() -> Self {
        Self {
            cores: 0,
            cpu_percent: 0.0,
            cpu_per_core: 0.0,
            cpu_history: Vec::new(),
            mem_total_gb: 0.0,
            mem_host_gb: 0.0,
            mem_engine_gb: 0.0,
            mem_free_gb: 0.0,
            mem_host_history: Vec::new(),
            mem_engine_history: Vec::new(),
            disk_total_gb: 0.0,
            disk_host_gb: 0.0,
            disk_engine_gb: 0.0,
            disk_free_gb: 0.0,
            workloads_running: 0,
            workloads_total: 0,
            workloads_uptime: "Live sample",
        }
    }
}

/// Full breakdown drawn by the maintenance disk analyzer.
#[derive(Clone, Copy, Debug, Default)]
pub struct StorageBreakdown {
    pub host_gb: f32,
    pub images_gb: f32,
    pub volumes_gb: f32,
    pub containers_gb: f32,
    pub cache_gb: f32,
    pub free_gb: f32,
}

impl StorageBreakdown {
    pub fn total_gb(&self) -> f32 {
        self.host_gb
            + self.images_gb
            + self.volumes_gb
            + self.containers_gb
            + self.cache_gb
            + self.free_gb
    }

    pub fn used_gb(&self) -> f32 {
        self.total_gb() - self.free_gb
    }
}

// ---------------------------------------------------------------------------
// Prune
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PruneKind {
    StoppedContainers,
    DanglingImages,
    UnusedImages,
    Volumes,
    Networks,
    BuilderCache,
    BuildkitCache,
    SystemPrune,
}

impl PruneKind {
    pub const ALL: [PruneKind; 8] = [
        PruneKind::StoppedContainers,
        PruneKind::DanglingImages,
        PruneKind::UnusedImages,
        PruneKind::Volumes,
        PruneKind::Networks,
        PruneKind::BuilderCache,
        PruneKind::BuildkitCache,
        PruneKind::SystemPrune,
    ];

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|kind| *kind == self).unwrap_or(0)
    }

    pub fn name(self) -> &'static str {
        match self {
            PruneKind::StoppedContainers => "Stopped containers",
            PruneKind::DanglingImages => "Dangling images",
            PruneKind::UnusedImages => "All unused images",
            PruneKind::Volumes => "Unused volumes",
            PruneKind::Networks => "Unused networks",
            PruneKind::BuilderCache => "Builder cache",
            PruneKind::BuildkitCache => "BuildKit cache",
            PruneKind::SystemPrune => "System prune -a",
        }
    }
}

#[derive(Clone, Debug)]
pub struct PruneItem {
    pub kind: PruneKind,
    pub detail: String,
    /// Human readable size, e.g. "1.44 GB". Empty when nothing is reclaimable.
    pub size: String,
    pub size_bytes: u64,
}

impl PruneItem {
    pub fn name(&self) -> &'static str {
        self.kind.name()
    }
}

pub fn default_prune_items() -> Vec<PruneItem> {
    PruneKind::ALL
        .into_iter()
        .map(|kind| PruneItem {
            kind,
            detail: "—".to_string(),
            size: String::new(),
            size_bytes: 0,
        })
        .collect()
}

/// Decimal units, matching `podman system df` output.
pub fn format_bytes(bytes: u64) -> String {
    let value = bytes as f64;
    if bytes == 0 {
        String::new()
    } else if value >= 1e9 {
        format!("{:.2} GB", value / 1e9)
    } else if value >= 1e6 {
        format!("{:.0} MB", value / 1e6)
    } else if value >= 1e3 {
        format!("{:.0} kB", value / 1e3)
    } else {
        format!("{bytes} B")
    }
}

// ---------------------------------------------------------------------------
// Small formatting helpers shared by the pages
// ---------------------------------------------------------------------------
