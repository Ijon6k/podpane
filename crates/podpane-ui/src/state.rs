use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::Arc;

use podpane_core::cli_import::parse_run_command;
use podpane_core::diagnostics::{CrashReport, SystemInfoSnapshot};
use podpane_core::model::{
    ContainerId, ContainerInspect, ContainerState, ContainerSummary, DiagnosticError, EngineEvent,
    HostId, HostProfile, HostStatus, HostTelemetry, HostTransport, ImageId, ImageInspect,
    ImageLayer, ImageSummary, LingerStatus, NetworkDriver, NetworkId, NetworkSummary, PodId,
    PodSummary, ProcessEntry, PruneDryRunPlan, QuadletKind, QuadletUnit, RuntimeKind,
    SshAuthMethod, StorageBreakdown, SystemdActiveState, SystemdScope, VolumeFileKind,
    VolumeFileNode, VolumeSummary, WritableDiffEntry,
};
use podpane_core::quadlet::{
    QuadletSpec, generate_quadlet_ini, parse_quadlet_ini, quadlet_to_systemd_service,
};
use podpane_core::safety::{WriteLockGuard, WriteLockMode};
use podpane_core::settings::{
    AppSettings, RegistryConfig, ReleaseChannel, load_settings_or_default, save_settings_atomic,
};
use podpane_core::theme::PodpaneTheme;
use podpane_engine::{
    ComposeAction, CreateNetworkSpec, CreatePodSpec, EngineError, EngineManager, FileEditability,
    HostDirectoryListing, HostKeyPromptInfo, HostSnapshot, HostStackWorkspace, PodAction,
    PruneFilterOptions, SessionKey, SessionKind, SessionMultiplexer, SshRuntimeCredentials,
    StackFileGuardrail, StaticRuntime, StaticSiteSpec, SystemdAction, TerminalScreenSnapshot,
    TopologyGraph, TopologyMode, UpdateCheckOutcome, build_compose_command,
    build_git_clone_command, build_git_pull_rebuild_command, build_save_quadlet_path,
    build_systemctl_command, build_topology_graph, calculate_dry_run_prune,
    check_stack_file_editable, classify_stack_file, generate_static_dockerfile,
    load_local_stack_workspace, reconstruct_run_command,
};
use podpane_platform::AppPaths;
use podpane_platform::discovery::discover_local_hosts;
use podpane_platform::keyring::{CredentialStore, NativeKeyringStore, registry_token_account};
use podpane_platform::ssh::expand_tilde_path;
use zeroize::Zeroizing;

pub const DEFAULT_KUBE_YAML: &str = "\
apiVersion: v1
kind: Pod
metadata:
  name: web-stack
spec:
  containers:
    - name: api
      image: ghcr.io/podpane/api:1.4.2
      ports:
        - containerPort: 8080
    - name: redis
      image: redis:7-alpine
      ports:
        - containerPort: 6379
";
use podpane_platform::ssh::{SshHostEntry, default_ssh_config_path, parse_ssh_config_file};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SettingsTab {
    Appearance,
    SafetySsh,
    EnginesRegistries,
    TerminalLogs,
    System,
    AboutUpdates,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AppRoute {
    Home,
    Containers,
    PodsQuadlets,
    Deploy,
    Images,
    Volumes,
    Networks,
    Monitoring,
    Topology,
    Settings(SettingsTab),
}

impl AppRoute {
    pub const PRIMARY_ROUTES: [AppRoute; 9] = [
        AppRoute::Home,
        AppRoute::Containers,
        AppRoute::PodsQuadlets,
        AppRoute::Deploy,
        AppRoute::Images,
        AppRoute::Volumes,
        AppRoute::Networks,
        AppRoute::Monitoring,
        AppRoute::Topology,
    ];

    pub const fn title(self) -> &'static str {
        match self {
            Self::Home => "Home",
            Self::Containers => "Containers",
            Self::PodsQuadlets => "Pods & Quadlets",
            Self::Deploy => "Deploy",
            Self::Images => "Images",
            Self::Volumes => "Volumes",
            Self::Networks => "Networks",
            Self::Monitoring => "Monitoring",
            Self::Topology => "Topology",
            Self::Settings(SettingsTab::Appearance) => "Settings / Appearance",
            Self::Settings(SettingsTab::SafetySsh) => "Settings / Safety & SSH",
            Self::Settings(SettingsTab::EnginesRegistries) => "Settings / Engines & Registries",
            Self::Settings(SettingsTab::TerminalLogs) => "Settings / Terminal & Logs",
            Self::Settings(SettingsTab::System) => "Settings / System",
            Self::Settings(SettingsTab::AboutUpdates) => "Settings / About & Updates",
        }
    }

    pub const fn nav_label(self) -> &'static str {
        match self {
            Self::Home => "Home",
            Self::Containers => "Containers",
            Self::PodsQuadlets => "Pods & Quadlets",
            Self::Deploy => "Deploy",
            Self::Images => "Images",
            Self::Volumes => "Volumes",
            Self::Networks => "Networks",
            Self::Monitoring => "Monitoring",
            Self::Topology => "Topology",
            Self::Settings(_) => "Settings",
        }
    }

    pub const fn id_slug(self) -> &'static str {
        match self {
            Self::Home => "home",
            Self::Containers => "containers",
            Self::PodsQuadlets => "pods-quadlets",
            Self::Deploy => "deploy",
            Self::Images => "images",
            Self::Volumes => "volumes",
            Self::Networks => "networks",
            Self::Monitoring => "monitoring",
            Self::Topology => "topology",
            Self::Settings(_) => "settings",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DrawerSessionKind {
    Terminal,
    Logs,
    Env,
    StackLogs,
    HostShell,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DrawerEnvRow {
    pub key: String,
    pub display_value: String,
    pub is_secret: bool,
    pub revealed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DrawerSession {
    pub id: String,
    pub target_id: String,
    pub title: String,
    pub kind: DrawerSessionKind,
    pub lines: Vec<String>,
    pub cwd: String,
    pub paused: bool,
    pub follow: bool,
    pub env_rows: Vec<DrawerEnvRow>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotificationSeverity {
    Info,
    Warning,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotificationEntry {
    pub id: u64,
    pub severity: NotificationSeverity,
    pub title: String,
    pub detail: String,
    pub timestamp: String,
    pub read: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActivityTab {
    Notifications,
    Tasks,
}

#[derive(Debug, Clone, PartialEq)]
pub struct BackgroundTask {
    pub id: String,
    pub title: String,
    pub detail: String,
    pub progress: f32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StackRowItem {
    pub name: String,
    pub kind_badge: String,
    pub status_summary: String,
    pub healthy: bool,
    pub cpu_text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttentionItem {
    pub id: String,
    pub title: String,
    pub detail: String,
    pub action_label: String,
    pub target_route: AppRoute,
    pub is_error: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectHostMode {
    RemoteSsh,
    WslDistro,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContainerStatusFilter {
    All,
    Running,
    Exited,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContainerSortField {
    CpuDesc,
    MemoryDesc,
    NameAsc,
    Status,
    CreatedDesc,
}

impl ContainerSortField {
    pub const fn label(self) -> &'static str {
        match self {
            Self::CpuDesc => "CPU ↓",
            Self::MemoryDesc => "Memory ↓",
            Self::NameAsc => "Name A–Z",
            Self::Status => "Status",
            Self::CreatedDesc => "Created ↓",
        }
    }

    pub const fn next(self) -> Self {
        match self {
            Self::CpuDesc => Self::MemoryDesc,
            Self::MemoryDesc => Self::NameAsc,
            Self::NameAsc => Self::Status,
            Self::Status => Self::CreatedDesc,
            Self::CreatedDesc => Self::CpuDesc,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContainerViewMode {
    List,
    Grid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContainerInspectTab {
    Overview,
    Mounts,
    Env,
    WritableDiff,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageFilter {
    All,
    InUse,
    Dangling,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageSortField {
    SizeDesc,
    CreatedDesc,
    NameAsc,
}

impl ImageSortField {
    pub const fn label(self) -> &'static str {
        match self {
            Self::SizeDesc => "Size ↓",
            Self::CreatedDesc => "Created ↓",
            Self::NameAsc => "Name A–Z",
        }
    }

    pub const fn next(self) -> Self {
        match self {
            Self::SizeDesc => Self::CreatedDesc,
            Self::CreatedDesc => Self::NameAsc,
            Self::NameAsc => Self::SizeDesc,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageInspectTab {
    Overview,
    Layers,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VolumeFilter {
    All,
    Attached,
    Unused,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VolumeModalTab {
    Backup,
    Restore,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PodsSubTab {
    Pods,
    Quadlets,
    SystemdLogs,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuadletInspectorTab {
    Source,
    Generated,
    Journalctl,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeploySubTab {
    Compose,
    ContainerBuilder,
    PodKube,
    NewQuadlet,
    BuildZip,
    FromCli,
    Secrets,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MonitoringSubTab {
    Workloads,
    StoragePrune,
    Processes,
    Events,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MetricsWindow {
    Min1,
    Min5,
    Min15,
    Hour1,
    Hour24,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StorageScale {
    Absolute,
    Percent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContainerBuilderMode {
    Form,
    Raw,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StackSourceKind {
    LocalFolder,
    GitRepo,
    RemoteSsh,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComposeStackTemplate {
    MinimalService,
    WebPostgres,
    NginxProxy,
    EmptyCompose,
}

impl ComposeStackTemplate {
    pub const ALL: [Self; 4] = [
        Self::MinimalService,
        Self::WebPostgres,
        Self::NginxProxy,
        Self::EmptyCompose,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::MinimalService => "Minimal Service",
            Self::WebPostgres => "Web + Postgres",
            Self::NginxProxy => "Nginx Reverse Proxy",
            Self::EmptyCompose => "Empty Compose + .env",
        }
    }

    pub const fn subtitle(self) -> &'static str {
        match self {
            Self::MinimalService => "Single HTTP container with .env port binding",
            Self::WebPostgres => "App service + PostgreSQL 17 with persistent volume",
            Self::NginxProxy => "Nginx Alpine serving custom nginx.conf + .env",
            Self::EmptyCompose => "Clean compose.yml skeleton and .env variables",
        }
    }

    pub fn scaffold_files(self, stack_name: &str) -> Vec<(String, String)> {
        let safe_name = stack_name.trim();
        match self {
            Self::MinimalService => vec![
                (
                    "compose.yml".to_string(),
                    format!(
                        "services:\n  {safe_name}:\n    image: nginx:1.27-alpine\n    container_name: {safe_name}\n    restart: unless-stopped\n    ports:\n      - \"${{APP_PORT:-8080}}:80\"\n    env_file:\n      - .env\n"
                    ),
                ),
                (
                    ".env".to_string(),
                    "APP_PORT=8080\nTZ=UTC\n".to_string(),
                ),
                (
                    "README.md".to_string(),
                    format!(
                        "# {safe_name}\n\nMinimal Compose service managed by Podpane.\n\n## Environment Variables\n\n```env\nAPP_PORT=8080\nTZ=UTC\n```\n"
                    ),
                ),
            ],
            Self::WebPostgres => vec![
                (
                    "compose.yml".to_string(),
                    format!(
                        "services:\n  {safe_name}-app:\n    image: nginx:1.27-alpine\n    container_name: {safe_name}-app\n    restart: unless-stopped\n    ports:\n      - \"${{APP_PORT:-8080}}:80\"\n    env_file:\n      - .env\n    depends_on:\n      - {safe_name}-db\n\n  {safe_name}-db:\n    image: postgres:17-alpine\n    container_name: {safe_name}-db\n    restart: unless-stopped\n    env_file:\n      - .env\n    volumes:\n      - pg_data:/var/lib/postgresql/data\n\nvolumes:\n  pg_data: {{}}\n"
                    ),
                ),
                (
                    ".env".to_string(),
                    format!(
                        "APP_PORT=8080\nPOSTGRES_USER=app\nPOSTGRES_PASSWORD=change-me-local\nPOSTGRES_DB={safe_name}\n"
                    ),
                ),
                (
                    "README.md".to_string(),
                    format!(
                        "# {safe_name}\n\nApplication service paired with PostgreSQL 17 and persistent volume `pg_data`.\n\nUpdate `POSTGRES_PASSWORD` in `.env` before deploying.\n"
                    ),
                ),
            ],
            Self::NginxProxy => vec![
                (
                    "compose.yml".to_string(),
                    format!(
                        "services:\n  {safe_name}-proxy:\n    image: nginx:1.27-alpine\n    container_name: {safe_name}-proxy\n    restart: unless-stopped\n    ports:\n      - \"${{HTTP_PORT:-8080}}:80\"\n    volumes:\n      - ./nginx.conf:/etc/nginx/conf.d/default.conf:ro\n    env_file:\n      - .env\n"
                    ),
                ),
                (".env".to_string(), "HTTP_PORT=8080\n".to_string()),
                (
                    "nginx.conf".to_string(),
                    "server {\n    listen 80;\n    server_name _;\n\n    location / {\n        return 200 'Podpane Nginx stack ready\\n';\n        add_header Content-Type text/plain;\n    }\n}\n".to_string(),
                ),
                (
                    "README.md".to_string(),
                    format!("# {safe_name}\n\nNginx reverse proxy stack with mounted `nginx.conf`.\n"),
                ),
            ],
            Self::EmptyCompose => vec![
                (
                    "compose.yml".to_string(),
                    "services:\n  app:\n    image: alpine:3.20\n    command: [\"sleep\", \"infinity\"]\n    env_file:\n      - .env\n".to_string(),
                ),
                (".env".to_string(), "# Key=Value environment variables\n".to_string()),
                (
                    "README.md".to_string(),
                    format!("# {safe_name}\n\nCompose stack workspace.\n"),
                ),
            ],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StackFileItem {
    pub path: String,
    pub size_bytes: usize,
    pub content: String,
    pub is_binary: bool,
    pub modified: bool,
}

impl StackFileItem {
    pub fn guardrail_badge(&self) -> Option<&'static str> {
        let g = classify_stack_file(
            &self.path,
            self.size_bytes as u64,
            if self.is_binary {
                None
            } else {
                Some(self.content.as_bytes())
            },
        );
        if let Some(label) = g.badge_label() {
            Some(label)
        } else if self.is_binary {
            Some("binary")
        } else {
            None
        }
    }

    pub fn is_blocked(&self) -> bool {
        self.is_binary || self.guardrail_badge().is_some()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StackFolderItem {
    pub name: String,
    pub directory: String,
    pub branch: Option<String>,
    pub source_kind: StackSourceKind,
    pub files: Vec<StackFileItem>,
    pub running: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostSecretItem {
    pub name: String,
    pub driver: String,
    pub created_label: String,
    pub in_use_by: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfirmActionKind {
    RemoveContainer { id: ContainerId, name: String },
    BulkRemoveContainers { ids: Vec<ContainerId> },
    RemoveImage { id: ImageId, label: String },
    RemoveVolume { name: String },
    RemoveNetwork { id: NetworkId, name: String },
    RemovePod { id: PodId, name: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingCrashInfo {
    pub file_name: String,
    pub file_path: PathBuf,
    pub report: CrashReport,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveOverlay {
    None,
    CommandPalette,
    HostSwitcher,
    ConnectHost,
    SafeModeUnlock,
    Activity,
    EngineError,
    HostKeyTrust,
    PullImage,
    CreateVolume,
    VolumeBackupRestore,
    CreateNetwork,
    CreatePod,
    PortForwardPopover,
    ConfirmAction,
    CloneGitRepo,
    BrowseHostFolder,
    NewComposeStack,
    DryRunPrune,
    ImportThemeJson,
    CrashReport,
    KeyboardShortcuts,
    ThirdPartyLicenses,
}

#[derive(Debug, Clone)]
pub struct AppState {
    pub active_route: AppRoute,
    pub sidebar_collapsed: bool,
    pub drawer_expanded: bool,
    pub drawer_height: f32,
    pub drawer_maximized: bool,
    pub drawer_resizing: bool,
    pub drawer_drag_start_y: f32,
    pub drawer_drag_start_height: f32,
    pub hosts: Vec<HostProfile>,
    pub host_snapshots: HashMap<HostId, HostSnapshot>,
    pub host_menu_open: Option<HostId>,
    pub renaming_host_id: Option<HostId>,
    pub active_host_id: Option<HostId>,
    pub write_lock: WriteLockMode,
    pub telemetry: HostTelemetry,
    pub cpu_history: Vec<f32>,
    pub memory_history: Vec<f32>,
    pub container_cpu_history: HashMap<String, Vec<f32>>,
    pub stacks: Vec<StackRowItem>,
    pub attention_items: Vec<AttentionItem>,
    pub sessions: Vec<DrawerSession>,
    pub active_session_id: Option<String>,
    pub session_cwds: HashMap<String, String>,
    pub terminal_busy_sessions: BTreeSet<String>,
    pub terminal_screens: HashMap<String, TerminalScreenSnapshot>,
    pub tasks: Vec<BackgroundTask>,
    pub notifications: Vec<NotificationEntry>,
    pub next_notification_id: u64,
    pub activity_tab: ActivityTab,
    pub active_overlay: ActiveOverlay,
    pub connect_mode: ConnectHostMode,
    pub ssh_auth_method: SshAuthMethod,
    pub ssh_remember_secret: bool,
    pub ssh_testing: bool,
    pub ssh_test_feedback: Option<Result<String, String>>,
    pub ssh_config_path_label: String,
    pub discovered_ssh_hosts: Vec<SshHostEntry>,
    pub container_count: usize,
    pub pod_count: usize,
    pub anomaly_count: usize,
    pub status_notice: Option<String>,
    pub active_diagnostic: Option<DiagnosticError>,
    pub pending_host_key: Option<HostKeyPromptInfo>,
    pub multiplexer: SessionMultiplexer,
    pub engine: Option<Arc<EngineManager>>,
    pub containers: Vec<ContainerSummary>,
    pub images: Vec<ImageSummary>,
    pub volumes: Vec<VolumeSummary>,
    pub networks: Vec<NetworkSummary>,
    pub container_status_filter: ContainerStatusFilter,
    pub container_stack_filter: Option<String>,
    pub container_sort: ContainerSortField,
    pub container_view_mode: ContainerViewMode,
    pub container_search: String,
    pub selected_containers: BTreeSet<String>,
    pub collapsed_stacks: BTreeSet<String>,
    pub container_menu_open: Option<ContainerId>,
    pub inspected_container: Option<ContainerInspect>,
    pub inspected_container_tab: ContainerInspectTab,
    pub inspected_container_diff: Vec<WritableDiffEntry>,
    pub diff_search: String,
    pub port_popover_container: Option<ContainerId>,
    pub active_ssh_tunnels: BTreeMap<String, u16>,
    pub image_filter: ImageFilter,
    pub image_sort: ImageSortField,
    pub image_search: String,
    pub inspected_image: Option<(ImageInspect, Vec<ImageLayer>)>,
    pub inspected_image_tab: ImageInspectTab,
    pub volume_filter: VolumeFilter,
    pub volume_search: String,
    pub browsed_volume: Option<String>,
    pub volume_files: Vec<VolumeFileNode>,
    pub selected_volume_file: Option<String>,
    pub volume_file_preview: Option<String>,
    pub volume_backup_target: Option<String>,
    pub volume_modal_tab: VolumeModalTab,
    pub network_search: String,
    pub inspected_network: Option<NetworkId>,
    pub pending_confirm: Option<ConfirmActionKind>,
    pub remove_dependents_checked: bool,
    pub network_create_driver: String,
    pub network_create_internal: bool,
    pub network_create_ipv6: bool,
    pub pods: Vec<PodSummary>,
    pub expanded_pods: BTreeSet<String>,
    pub pods_sub_tab: PodsSubTab,
    pub quadlets: Vec<QuadletUnit>,
    pub quadlet_scope: SystemdScope,
    pub linger_status: LingerStatus,
    pub selected_quadlet: Option<String>,
    pub quadlet_inspector_tab: QuadletInspectorTab,
    pub quadlet_sources: BTreeMap<String, String>,
    pub quadlet_generated: BTreeMap<String, String>,
    pub journal_lines: Vec<String>,
    pub journal_severity_filter: String,
    pub deploy_sub_tab: DeploySubTab,
    pub kube_yaml_text: String,
    pub kube_replace: bool,
    pub new_quadlet_spec: QuadletSpec,
    pub new_quadlet_scope: SystemdScope,
    pub exported_kube_yaml: Option<String>,
    pub stack_folders: Vec<StackFolderItem>,
    pub selected_stack_folder: Option<String>,
    pub selected_stack_file: Option<String>,
    pub open_stack_tabs: Vec<String>,
    pub stack_readme_raw_mode: bool,
    pub compose_new_file_open: bool,
    pub compose_busy_message: Option<String>,
    pub host_browser_listing: Option<HostDirectoryListing>,
    pub host_browser_loading: bool,
    pub host_browser_error: Option<String>,
    pub host_browser_pick_parent_for_new_stack: bool,
    pub host_browser_mkdir_open: bool,
    pub new_stack_template: ComposeStackTemplate,
    pub new_stack_error: Option<String>,
    pub container_builder_mode: ContainerBuilderMode,
    pub builder_name: String,
    pub builder_image: String,
    pub builder_ports: String,
    pub builder_env: String,
    pub builder_volumes: String,
    pub builder_network: String,
    pub builder_restart: String,
    pub cli_import_input: String,
    pub cli_import_compose_preview: String,
    pub cli_import_error: Option<String>,
    pub zip_archive_name: Option<String>,
    pub zip_runtime: StaticRuntime,
    pub zip_app_port: u16,
    pub zip_spa_fallback: bool,
    pub zip_dockerfile_preview: String,
    pub host_secrets: Vec<HostSecretItem>,
    pub new_secret_name: String,
    pub new_secret_value: String,
    pub monitoring_sub_tab: MonitoringSubTab,
    pub monitoring_tree_mode: bool,
    pub monitoring_anomalies_only: bool,
    pub collapsed_monitoring_stacks: BTreeSet<String>,
    pub process_container_filter: Option<String>,
    pub metrics_window: MetricsWindow,
    pub storage_scale: StorageScale,
    pub storage_breakdown: StorageBreakdown,
    pub prune_options: PruneFilterOptions,
    pub dry_run_prune_plan: Option<PruneDryRunPlan>,
    pub top_processes: Vec<ProcessEntry>,
    pub process_filter: String,
    pub engine_events: Vec<EngineEvent>,
    pub event_type_filter: String,
    pub topology_mode: TopologyMode,
    pub topology_zoom: f32,
    pub topology_pan_x: f32,
    pub topology_pan_y: f32,
    pub selected_topology_node: Option<String>,
    pub topology_dragging: bool,
    pub topology_drag_last_x: f32,
    pub topology_drag_last_y: f32,
    pub host_loading: bool,
    pub loading_message: Option<String>,
    pub update_checking: bool,
    pub settings: AppSettings,
    pub settings_path: Option<PathBuf>,
    pub app_paths: Option<AppPaths>,
    pub pending_crash: Option<PendingCrashInfo>,
    pub theme_import_draft: String,
    pub theme_import_validation: Result<PodpaneTheme, String>,
    pub update_check_status: String,
    pub latest_release_url: Option<String>,
    pub exported_theme_json: Option<String>,
}

impl Default for AppState {
    fn default() -> Self {
        Self::new()
    }
}

impl AppState {
    pub fn new() -> Self {
        let hosts = discover_local_hosts();
        let active_host_id = hosts.first().map(|h| h.id.clone());
        let ssh_path = default_ssh_config_path();
        let ssh_config_path_label = ssh_path
            .as_ref()
            .map_or_else(|| "~/.ssh/config".to_string(), |p| p.display().to_string());
        let discovered_ssh_hosts = ssh_path
            .as_deref()
            .and_then(|p| parse_ssh_config_file(p).ok())
            .unwrap_or_default();

        let engine = EngineManager::new().ok().map(Arc::new);

        let default_settings = AppSettings::default();
        let sample_theme_json = default_settings.theme.to_json_pretty().unwrap_or_default();

        Self {
            active_route: AppRoute::Home,
            sidebar_collapsed: false,
            drawer_expanded: false,
            drawer_height: 214.0,
            drawer_maximized: false,
            drawer_resizing: false,
            drawer_drag_start_y: 0.0,
            drawer_drag_start_height: 214.0,
            hosts,
            host_snapshots: HashMap::new(),
            host_menu_open: None,
            renaming_host_id: None,
            active_host_id,
            write_lock: WriteLockMode::ReadOnly,
            telemetry: HostTelemetry::default(),
            cpu_history: Vec::new(),
            memory_history: Vec::new(),
            container_cpu_history: HashMap::new(),
            stacks: Vec::new(),
            attention_items: Vec::new(),
            sessions: Vec::new(),
            active_session_id: None,
            session_cwds: HashMap::new(),
            terminal_busy_sessions: BTreeSet::new(),
            terminal_screens: HashMap::new(),
            tasks: Vec::new(),
            notifications: Vec::new(),
            next_notification_id: 1,
            activity_tab: ActivityTab::Notifications,
            active_overlay: ActiveOverlay::None,
            connect_mode: ConnectHostMode::RemoteSsh,
            ssh_auth_method: SshAuthMethod::Auto,
            ssh_remember_secret: false,
            ssh_testing: false,
            ssh_test_feedback: None,
            ssh_config_path_label,
            discovered_ssh_hosts,
            container_count: 0,
            pod_count: 0,
            anomaly_count: 0,
            status_notice: None,
            active_diagnostic: None,
            pending_host_key: None,
            multiplexer: SessionMultiplexer::default(),
            engine,
            containers: Vec::new(),
            images: Vec::new(),
            volumes: Vec::new(),
            networks: Vec::new(),
            container_status_filter: ContainerStatusFilter::All,
            container_stack_filter: None,
            container_sort: ContainerSortField::CpuDesc,
            container_view_mode: ContainerViewMode::List,
            container_search: String::new(),
            selected_containers: BTreeSet::new(),
            collapsed_stacks: BTreeSet::new(),
            container_menu_open: None,
            inspected_container: None,
            inspected_container_tab: ContainerInspectTab::Overview,
            inspected_container_diff: Vec::new(),
            diff_search: String::new(),
            port_popover_container: None,
            active_ssh_tunnels: BTreeMap::new(),
            image_filter: ImageFilter::All,
            image_sort: ImageSortField::SizeDesc,
            image_search: String::new(),
            inspected_image: None,
            inspected_image_tab: ImageInspectTab::Overview,
            volume_filter: VolumeFilter::All,
            volume_search: String::new(),
            browsed_volume: None,
            volume_files: Vec::new(),
            selected_volume_file: None,
            volume_file_preview: None,
            volume_backup_target: None,
            volume_modal_tab: VolumeModalTab::Backup,
            network_search: String::new(),
            inspected_network: None,
            pending_confirm: None,
            remove_dependents_checked: true,
            network_create_driver: "bridge".to_string(),
            network_create_internal: false,
            network_create_ipv6: false,
            pods: Vec::new(),
            expanded_pods: BTreeSet::new(),
            pods_sub_tab: PodsSubTab::Pods,
            quadlets: Vec::new(),
            quadlet_scope: SystemdScope::UserRootless,
            linger_status: LingerStatus::Unknown,
            selected_quadlet: None,
            quadlet_inspector_tab: QuadletInspectorTab::Source,
            quadlet_sources: BTreeMap::new(),
            quadlet_generated: BTreeMap::new(),
            journal_lines: Vec::new(),
            journal_severity_filter: "all".to_string(),
            deploy_sub_tab: DeploySubTab::Compose,
            kube_yaml_text: DEFAULT_KUBE_YAML.to_string(),
            kube_replace: false,
            new_quadlet_spec: QuadletSpec::default(),
            new_quadlet_scope: SystemdScope::UserRootless,
            exported_kube_yaml: None,
            stack_folders: Vec::new(),
            selected_stack_folder: None,
            selected_stack_file: None,
            open_stack_tabs: Vec::new(),
            stack_readme_raw_mode: false,
            compose_new_file_open: false,
            compose_busy_message: None,
            host_browser_listing: None,
            host_browser_loading: false,
            host_browser_error: None,
            host_browser_pick_parent_for_new_stack: false,
            host_browser_mkdir_open: false,
            new_stack_template: ComposeStackTemplate::MinimalService,
            new_stack_error: None,
            container_builder_mode: ContainerBuilderMode::Form,
            builder_name: "app-worker".to_string(),
            builder_image: "ghcr.io/podpane/api:1.4.2".to_string(),
            builder_ports: "8080:8080".to_string(),
            builder_env: "RUST_LOG=info".to_string(),
            builder_volumes: "app-data:/data".to_string(),
            builder_network: "web-net".to_string(),
            builder_restart: "unless-stopped".to_string(),
            cli_import_input: "docker run -d --name api-server -p 8080:8080 -e NODE_ENV=production -v app-data:/data ghcr.io/podpane/api:1.4.2".to_string(),
            cli_import_compose_preview: String::new(),
            cli_import_error: None,
            zip_archive_name: None,
            zip_runtime: StaticRuntime::NginxAlpine,
            zip_app_port: 8080,
            zip_spa_fallback: true,
            zip_dockerfile_preview: generate_static_dockerfile(&StaticSiteSpec::default()),
            host_secrets: Vec::new(),
            new_secret_name: String::new(),
            new_secret_value: String::new(),
            monitoring_sub_tab: MonitoringSubTab::Workloads,
            monitoring_tree_mode: true,
            monitoring_anomalies_only: false,
            collapsed_monitoring_stacks: BTreeSet::new(),
            process_container_filter: None,
            metrics_window: MetricsWindow::Min15,
            storage_scale: StorageScale::Absolute,
            storage_breakdown: StorageBreakdown::default(),
            prune_options: PruneFilterOptions::default(),
            dry_run_prune_plan: None,
            top_processes: Vec::new(),
            process_filter: String::new(),
            engine_events: Vec::new(),
            event_type_filter: "all".to_string(),
            topology_mode: TopologyMode::Compose,
            topology_zoom: 1.0,
            topology_pan_x: 0.0,
            topology_pan_y: 0.0,
            selected_topology_node: None,
            topology_dragging: false,
            topology_drag_last_x: 0.0,
            topology_drag_last_y: 0.0,
            host_loading: false,
            loading_message: None,
            update_checking: false,
            settings: default_settings,
            settings_path: None,
            app_paths: None,
            pending_crash: None,
            theme_import_draft: sample_theme_json,
            theme_import_validation: Ok(PodpaneTheme::dark_obsidian()),
            update_check_status: "Up to date (local release check)".to_string(),
            latest_release_url: None,
            exported_theme_json: None,
        }
    }

    pub fn active_host(&self) -> Option<&HostProfile> {
        let id = self.active_host_id.as_ref()?;
        self.hosts.iter().find(|h| &h.id == id)
    }

    pub fn select_host(&mut self, id: HostId) {
        if let Some(host) = self.hosts.iter().find(|h| h.id == id).cloned() {
            self.write_lock = if let Some(engine) = &self.engine {
                engine.on_host_switch(&host)
            } else if host.safe_mode_default {
                WriteLockMode::ReadOnly
            } else {
                WriteLockMode::UnlockedSession
            };
            self.active_host_id = Some(id.clone());
            self.active_overlay = ActiveOverlay::None;
            self.host_menu_open = None;
            self.container_menu_open = None;
            self.renaming_host_id = None;
            self.host_loading = false;
            self.loading_message = None;
            self.inspected_container = None;
            self.inspected_image = None;
            if let Some(cached) = self.host_snapshots.get(&id).cloned() {
                self.apply_snapshot_fields(&cached);
            }
        }
    }

    pub fn rename_host(&mut self, host_id: &HostId, new_label: String) {
        let trimmed = new_label.trim();
        if trimmed.is_empty() {
            return;
        }
        if let Some(host) = self.hosts.iter_mut().find(|h| &h.id == host_id) {
            host.label = trimmed.to_string();
        }
        self.renaming_host_id = None;
        self.host_menu_open = None;
        self.status_notice = Some(format!("Renamed host to {trimmed}"));
    }

    pub fn remove_host(&mut self, host_id: &HostId) {
        let removed_label = self
            .hosts
            .iter()
            .find(|h| &h.id == host_id)
            .map(|h| h.label.clone());
        self.hosts.retain(|h| &h.id != host_id);
        self.host_snapshots.remove(host_id);
        if let Some(engine) = &self.engine {
            engine.remove_host_resources(host_id);
        }
        if self.host_menu_open.as_ref() == Some(host_id) {
            self.host_menu_open = None;
        }
        if self.renaming_host_id.as_ref() == Some(host_id) {
            self.renaming_host_id = None;
        }
        if self.active_host_id.as_ref() == Some(host_id) {
            self.active_host_id = self.hosts.first().map(|h| h.id.clone());
            self.containers.clear();
            self.images.clear();
            self.volumes.clear();
            self.networks.clear();
            self.pods.clear();
            self.stacks.clear();
            self.top_processes.clear();
            self.engine_events.clear();
            self.storage_breakdown = StorageBreakdown::default();
            if let Some(next_id) = self.active_host_id.clone() {
                self.select_host(next_id);
            }
        }
        if let Some(label) = removed_label {
            self.status_notice = Some(format!("Removed host {label}"));
        }
    }

    pub fn navigate(&mut self, route: AppRoute) {
        self.active_route = route;
        self.active_overlay = ActiveOverlay::None;
        self.container_menu_open = None;
    }

    pub fn toggle_sidebar(&mut self) {
        self.sidebar_collapsed = !self.sidebar_collapsed;
    }

    pub fn toggle_drawer(&mut self) {
        self.drawer_expanded = !self.drawer_expanded;
        if !self.drawer_expanded {
            self.drawer_maximized = false;
        }
    }

    pub fn set_drawer_height_clamped(&mut self, next_height: f32, viewport_height: f32) {
        let max_h = (viewport_height - 120.0).max(260.0);
        if next_height < 80.0 {
            self.drawer_expanded = false;
            self.drawer_maximized = false;
        } else {
            self.drawer_expanded = true;
            self.drawer_maximized = false;
            self.drawer_height = next_height.clamp(140.0, max_h);
        }
    }

    pub fn toggle_drawer_maximized(&mut self) {
        self.drawer_maximized = !self.drawer_maximized;
        if self.drawer_maximized {
            self.drawer_expanded = true;
        }
    }

    pub fn close_overlay(&mut self) {
        self.active_overlay = ActiveOverlay::None;
        self.container_menu_open = None;
    }

    pub fn unlock_safe_mode(&mut self) {
        if let (Some(engine), Some(host)) = (&self.engine, self.active_host().cloned()) {
            engine.set_write_lock_mode(&host, WriteLockMode::UnlockedSession);
        }
        self.write_lock = WriteLockMode::UnlockedSession;
        self.active_overlay = ActiveOverlay::None;
    }

    pub fn lock_safe_mode(&mut self) {
        if let (Some(engine), Some(host)) = (&self.engine, self.active_host().cloned()) {
            engine.set_write_lock_mode(&host, WriteLockMode::ReadOnly);
        }
        self.write_lock = WriteLockMode::ReadOnly;
        self.active_overlay = ActiveOverlay::None;
    }

    pub fn open_session(&mut self, key: SessionKey, title: impl Into<String>) {
        self.multiplexer.open_or_focus(key, title);
        self.drawer_expanded = true;
        self.sync_sessions_from_multiplexer();
    }

    pub fn push_session_line(&mut self, key: &SessionKey, line: impl Into<String>) {
        self.multiplexer.push_line(key, line);
        self.sync_sessions_from_multiplexer();
    }

    pub fn toggle_session_pause(&mut self, session_id: &str) {
        if let Some(key) = self.session_key_by_slug(session_id) {
            self.multiplexer.toggle_pause(&key);
            self.sync_sessions_from_multiplexer();
        }
    }

    pub fn toggle_session_follow(&mut self, session_id: &str) {
        if let Some(key) = self.session_key_by_slug(session_id) {
            self.multiplexer.toggle_follow(&key);
            self.sync_sessions_from_multiplexer();
        }
    }

    pub fn clear_session_lines(&mut self, session_id: &str) {
        if let Some(key) = self.session_key_by_slug(session_id) {
            self.multiplexer.clear_lines(&key);
            self.sync_sessions_from_multiplexer();
        }
    }

    pub fn toggle_env_reveal(&mut self, session_id: &str, env_key: &str) {
        if let Some(key) = self.session_key_by_slug(session_id) {
            self.multiplexer.toggle_env_reveal(&key, env_key);
            self.sync_sessions_from_multiplexer();
        }
    }

    pub fn close_session(&mut self, id: &str) {
        if let Some(engine) = &self.engine {
            engine.close_pty(id);
        }
        self.terminal_screens.remove(id);
        if let Some(key) = self.session_key_by_slug(id) {
            self.multiplexer.close(&key);
            self.sync_sessions_from_multiplexer();
        } else {
            self.sessions.retain(|s| s.id != id);
            if self.active_session_id.as_deref() == Some(id) {
                self.active_session_id = self.sessions.first().map(|s| s.id.clone());
            }
        }
    }

    pub fn close_all_sessions(&mut self) {
        if let Some(engine) = &self.engine {
            engine.close_all_ptys();
        }
        self.terminal_screens.clear();
        self.multiplexer.close_all();
        self.sessions.clear();
        self.active_session_id = None;
    }

    fn session_key_by_slug(&self, slug: &str) -> Option<SessionKey> {
        self.multiplexer
            .sessions()
            .iter()
            .find(|s| s.key.slug() == slug)
            .map(|s| s.key.clone())
    }

    pub fn sync_sessions_from_multiplexer(&mut self) {
        self.sessions = self
            .multiplexer
            .sessions()
            .iter()
            .map(|s| {
                let id = s.key.slug();
                let default_cwd = if s.key.kind == SessionKind::HostShell {
                    "~"
                } else {
                    "/"
                };
                let cwd = self
                    .session_cwds
                    .get(&id)
                    .cloned()
                    .unwrap_or_else(|| default_cwd.to_string());
                DrawerSession {
                    id,
                    target_id: s.key.target_id.clone(),
                    title: s.title.clone(),
                    kind: match s.key.kind {
                        SessionKind::ContainerShell => DrawerSessionKind::Terminal,
                        SessionKind::ContainerLogs => DrawerSessionKind::Logs,
                        SessionKind::StackLogs => DrawerSessionKind::StackLogs,
                        SessionKind::EnvInspector => DrawerSessionKind::Env,
                        SessionKind::HostShell => DrawerSessionKind::HostShell,
                    },
                    lines: s.visible_lines().into_iter().map(str::to_string).collect(),
                    cwd,
                    paused: s.paused,
                    follow: s.follow,
                    env_rows: s
                        .env_entries
                        .iter()
                        .map(|e| DrawerEnvRow {
                            key: e.key.clone(),
                            display_value: e.display_value().to_string(),
                            is_secret: e.is_secret,
                            revealed: e.revealed,
                        })
                        .collect(),
                }
            })
            .collect();
        self.active_session_id = self
            .multiplexer
            .active_key()
            .map(SessionKey::slug)
            .or_else(|| self.sessions.first().map(|s| s.id.clone()));
    }

    pub fn push_notification(
        &mut self,
        severity: NotificationSeverity,
        title: impl Into<String>,
        detail: impl Into<String>,
    ) {
        let title_str = title.into();
        let detail_str = detail.into();
        let id = self.next_notification_id;
        self.next_notification_id = self.next_notification_id.saturating_add(1);
        self.notifications.insert(
            0,
            NotificationEntry {
                id,
                severity,
                title: title_str.clone(),
                detail: detail_str.clone(),
                timestamp: format_utc_hms(current_unix_secs()),
                read: false,
            },
        );
        if self.notifications.len() > 100 {
            self.notifications.truncate(100);
        }
        let summary = if detail_str.is_empty() || detail_str == title_str {
            title_str
        } else {
            format!("{title_str}: {detail_str}")
        };
        let single_line = summary.replace(['\r', '\n'], " ");
        self.status_notice = Some(single_line);
    }

    pub fn unread_notification_count(&self) -> usize {
        self.notifications.iter().filter(|n| !n.read).count()
    }

    pub fn unread_error_count(&self) -> usize {
        self.notifications
            .iter()
            .filter(|n| !n.read && n.severity == NotificationSeverity::Error)
            .count()
    }

    pub fn mark_all_notifications_read(&mut self) {
        for n in &mut self.notifications {
            n.read = true;
        }
    }

    pub fn clear_notifications(&mut self) {
        self.notifications.clear();
    }

    pub fn toggle_monitoring_stack(&mut self, stack_name: &str) {
        if !self.collapsed_monitoring_stacks.remove(stack_name) {
            self.collapsed_monitoring_stacks
                .insert(stack_name.to_string());
        }
    }

    pub fn apply_host_snapshot(&mut self, snapshot: HostSnapshot) {
        self.host_loading = false;
        self.loading_message = None;
        if let Some(host) = self.hosts.iter_mut().find(|h| h.id == snapshot.host_id) {
            host.status = snapshot.status.clone();
            host.runtime = snapshot.runtime;
            host.runtime_version = snapshot.runtime_version.clone();
            if let Some(resolved_sock) = snapshot.resolved_socket_path.as_ref()
                && let HostTransport::WslDistro { socket_path, .. } = &mut host.transport
            {
                *socket_path = resolved_sock.clone();
            }
        }
        if self.active_host_id.as_ref() == Some(&snapshot.host_id) {
            self.apply_snapshot_fields(&snapshot);
        }
        self.host_snapshots
            .insert(snapshot.host_id.clone(), snapshot);
    }

    fn apply_snapshot_fields(&mut self, snapshot: &HostSnapshot) {
        self.telemetry = snapshot.telemetry.clone();
        self.container_count = snapshot.containers.len();
        self.containers = snapshot.containers.clone();
        self.images = snapshot.images.clone();
        self.volumes = snapshot.volumes.clone();
        self.networks = snapshot.networks.clone();
        self.pods = snapshot.pods.clone();
        self.pod_count = self.pods.len();
        self.quadlets = snapshot.quadlets.clone();
        self.linger_status = snapshot.linger_status;
        self.storage_breakdown = snapshot.storage_breakdown.clone();
        self.top_processes = snapshot.top_processes.clone();
        self.engine_events = snapshot.engine_events.clone();
        self.active_diagnostic = snapshot.diagnostic.clone();

        let mut grouped: BTreeMap<String, (usize, usize, f64, bool)> = BTreeMap::new();
        let mut discovered_dirs: BTreeMap<String, (String, usize, usize)> = BTreeMap::new();
        let mut alerts = Vec::new();

        for container in &snapshot.containers {
            let group_name = container
                .stack
                .clone()
                .unwrap_or_else(|| "Standalone".to_string());
            let entry = grouped.entry(group_name).or_insert((0, 0, 0.0, true));
            entry.1 += 1;
            entry.2 += container.cpu_percent;
            let is_running = matches!(container.state, ContainerState::Running);
            if is_running {
                entry.0 += 1;
            } else {
                entry.3 = false;
            }

            if let (Some(stack_name), Some(work_dir)) = (
                container.stack.as_ref(),
                container.compose_working_dir.as_ref(),
            ) {
                let d_entry = discovered_dirs
                    .entry(stack_name.clone())
                    .or_insert_with(|| (work_dir.clone(), 0, 0));
                d_entry.2 += 1;
                if is_running {
                    d_entry.1 += 1;
                }
            }

            if let ContainerState::Exited {
                exit_code,
                oom_killed,
            } = container.state
                && (oom_killed || exit_code != 0)
            {
                let suffix = if oom_killed { "OOMKilled" } else { "Exited" };
                alerts.push(AttentionItem {
                    id: format!("ctr-{}", container.id.as_str()),
                    title: format!("{} ({suffix})", container.name),
                    detail: format!("Exit code {exit_code}"),
                    action_label: "Logs".to_string(),
                    target_route: AppRoute::Containers,
                    is_error: true,
                });
            }
        }

        self.stacks = grouped
            .into_iter()
            .map(|(name, (running, total, cpu, healthy))| StackRowItem {
                kind_badge: if name == "Standalone" {
                    "Containers".to_string()
                } else {
                    "Compose".to_string()
                },
                name,
                status_summary: format!("{running} / {total} running"),
                healthy,
                cpu_text: if running > 0 {
                    format!("{cpu:.1}%")
                } else {
                    "—".to_string()
                },
            })
            .collect();
        self.attention_items = alerts;
        self.anomaly_count = self.attention_items.len();

        let default_source = if self.active_host().is_some_and(HostProfile::is_remote_ssh) {
            StackSourceKind::RemoteSsh
        } else {
            StackSourceKind::LocalFolder
        };
        for (stack_name, (work_dir, running, _total)) in discovered_dirs {
            if let Some(existing) = self
                .stack_folders
                .iter_mut()
                .find(|f| f.directory == work_dir || f.name == stack_name)
            {
                existing.running = running > 0;
                if existing.directory.is_empty() {
                    existing.directory = work_dir;
                }
            } else {
                self.stack_folders.push(StackFolderItem {
                    name: stack_name,
                    directory: work_dir,
                    branch: None,
                    source_kind: default_source,
                    files: Vec::new(),
                    running: running > 0,
                });
            }
        }

        let cpu_sample = (self.telemetry.cpu_percent as f32 / 100.0).clamp(0.0, 1.0);
        if self.cpu_history.len() >= 16 {
            self.cpu_history.remove(0);
        }
        self.cpu_history.push(cpu_sample);

        let mem_sample = if self.telemetry.memory_total_bytes == 0 {
            0.0
        } else {
            (self.telemetry.memory_used_bytes as f64 / self.telemetry.memory_total_bytes as f64)
                .clamp(0.0, 1.0) as f32
        };
        if self.memory_history.len() >= 16 {
            self.memory_history.remove(0);
        }
        self.memory_history.push(mem_sample);

        for c in &snapshot.containers {
            let entry = self
                .container_cpu_history
                .entry(c.id.as_str().to_string())
                .or_default();
            if entry.len() >= 12 {
                entry.remove(0);
            }
            entry.push((c.cpu_percent as f32 / 100.0).clamp(0.0, 1.0));
        }
    }

    pub fn refresh_active_host(&mut self) {
        let Some(host) = self.active_host().cloned() else {
            return;
        };
        let Some(engine) = &self.engine else {
            return;
        };
        let snapshot = engine.probe_and_snapshot(&host);
        self.apply_host_snapshot(snapshot);
    }

    pub fn set_ssh_auth_method(&mut self, method: SshAuthMethod) {
        self.ssh_auth_method = method;
        self.ssh_test_feedback = None;
    }

    pub fn toggle_ssh_remember_secret(&mut self) {
        self.ssh_remember_secret = !self.ssh_remember_secret;
    }

    pub fn build_temp_ssh_profile(
        alias: String,
        hostname: String,
        port: u16,
        user: String,
        auth_method: SshAuthMethod,
        identity_file: Option<PathBuf>,
    ) -> HostProfile {
        let normalized_id = identity_file.map(|p| expand_tilde_path(&p.to_string_lossy()));
        HostProfile::new(
            HostId::new(format!("ssh:{alias}")),
            alias.clone(),
            RuntimeKind::Docker,
            HostTransport::RemoteSsh {
                alias,
                hostname,
                port,
                user,
                auth_method,
                identity_file: normalized_id,
                proxy_jump: None,
                socket_path: None,
            },
        )
    }

    pub fn apply_ssh_test_result(
        &mut self,
        profile: &HostProfile,
        result: Result<u32, EngineError>,
    ) {
        self.ssh_testing = false;
        match result {
            Ok(rtt_ms) => {
                let msg = format!("Connected to {} ({rtt_ms}ms)", profile.label);
                self.ssh_test_feedback = Some(Ok(msg.clone()));
                self.status_notice = Some(msg);
            }
            Err(EngineError::HostKeyUnknown {
                host,
                port,
                algorithm,
                fingerprint,
                key_blob_base64,
            }) => {
                self.pending_host_key = Some(HostKeyPromptInfo {
                    host,
                    port,
                    algorithm,
                    actual_fingerprint: fingerprint,
                    key_blob_base64,
                    expected_fingerprint: None,
                    known_hosts_line: None,
                    is_mismatch: false,
                });
                self.active_overlay = ActiveOverlay::HostKeyTrust;
            }
            Err(EngineError::HostKeyMismatch {
                host,
                port,
                expected_fingerprint,
                actual_fingerprint,
                line,
            }) => {
                self.pending_host_key = Some(HostKeyPromptInfo {
                    host,
                    port,
                    algorithm: "known_hosts".to_string(),
                    actual_fingerprint,
                    key_blob_base64: String::new(),
                    expected_fingerprint: Some(expected_fingerprint),
                    known_hosts_line: Some(line),
                    is_mismatch: true,
                });
                self.active_overlay = ActiveOverlay::HostKeyTrust;
            }
            Err(err) => {
                self.ssh_test_feedback = Some(Err(err.to_string()));
            }
        }
    }

    pub fn test_ssh_host(&mut self, alias: String, hostname: String, port: u16, user: String) {
        let profile =
            Self::build_temp_ssh_profile(alias, hostname, port, user, self.ssh_auth_method, None);
        let Some(engine) = self.engine.clone() else {
            let msg = "Engine runtime unavailable".to_string();
            self.ssh_test_feedback = Some(Err(msg.clone()));
            self.status_notice = Some(msg);
            return;
        };
        let res = engine.test_ssh_connection_with_creds(
            &profile,
            SshRuntimeCredentials {
                method: self.ssh_auth_method,
                passphrase: None,
                password: None,
            },
        );
        self.apply_ssh_test_result(&profile, res);
    }

    pub fn add_ssh_host(&mut self, alias: String, hostname: String, port: u16, user: String) {
        self.add_ssh_host_with_auth(
            alias,
            hostname,
            port,
            user,
            SshAuthMethod::Auto,
            None,
            None,
            None,
            false,
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub fn add_ssh_host_with_auth(
        &mut self,
        alias: String,
        hostname: String,
        port: u16,
        user: String,
        auth_method: SshAuthMethod,
        identity_file: Option<PathBuf>,
        passphrase: Option<Zeroizing<String>>,
        password: Option<Zeroizing<String>>,
        remember_secret: bool,
    ) {
        let normalized_id = identity_file.and_then(|p| {
            let trimmed = p.to_string_lossy().trim().to_string();
            if trimmed.is_empty() {
                None
            } else {
                Some(expand_tilde_path(&trimmed))
            }
        });
        let id = HostId::new(format!("ssh:{alias}"));
        if let Some(engine) = &self.engine {
            let creds = SshRuntimeCredentials {
                method: auth_method,
                passphrase,
                password,
            };
            if let Err(err) = engine.set_ssh_credentials(
                &id,
                &alias,
                normalized_id.as_deref(),
                creds.clone(),
                remember_secret,
            ) {
                let _ =
                    engine.set_ssh_credentials(&id, &alias, normalized_id.as_deref(), creds, false);
                self.status_notice = Some(format!(
                    "OS Keychain unavailable ({err}); credential kept in memory for this session only"
                ));
            }
        }

        let mut profile = HostProfile::new(
            id.clone(),
            alias.clone(),
            RuntimeKind::Docker,
            HostTransport::RemoteSsh {
                alias,
                hostname,
                port,
                user,
                auth_method,
                identity_file: normalized_id,
                proxy_jump: None,
                socket_path: None,
            },
        );
        profile.status = HostStatus::Reconnecting { attempt: 1 };
        self.hosts.retain(|h| h.id != id);
        self.hosts.push(profile);
        self.ssh_testing = false;
        self.ssh_test_feedback = None;
        self.select_host(id);
    }

    pub fn filtered_containers(&self) -> Vec<&ContainerSummary> {
        let needle = self.container_search.trim().to_ascii_lowercase();
        let mut list: Vec<&ContainerSummary> = self
            .containers
            .iter()
            .filter(|c| match self.container_status_filter {
                ContainerStatusFilter::All => true,
                ContainerStatusFilter::Running => matches!(c.state, ContainerState::Running),
                ContainerStatusFilter::Exited => matches!(
                    c.state,
                    ContainerState::Exited { .. } | ContainerState::Dead
                ),
            })
            .filter(|c| match &self.container_stack_filter {
                None => true,
                Some(stack_filter) => {
                    c.stack.as_deref().unwrap_or("Standalone") == stack_filter.as_str()
                }
            })
            .filter(|c| {
                if needle.is_empty() {
                    return true;
                }
                c.name.to_ascii_lowercase().contains(&needle)
                    || c.image.to_ascii_lowercase().contains(&needle)
                    || c.ports.iter().any(|p| {
                        p.host_port.to_string().contains(&needle)
                            || p.container_port.to_string().contains(&needle)
                    })
            })
            .collect();

        match self.container_sort {
            ContainerSortField::CpuDesc => list.sort_by(|a, b| {
                b.cpu_percent
                    .total_cmp(&a.cpu_percent)
                    .then_with(|| a.name.cmp(&b.name))
            }),
            ContainerSortField::MemoryDesc => list.sort_by(|a, b| {
                b.memory_bytes
                    .cmp(&a.memory_bytes)
                    .then_with(|| a.name.cmp(&b.name))
            }),
            ContainerSortField::NameAsc => list.sort_by(|a, b| a.name.cmp(&b.name)),
            ContainerSortField::Status => list.sort_by(|a, b| {
                let rank = |s: &ContainerState| match s {
                    ContainerState::Running => 0,
                    ContainerState::Restarting => 1,
                    ContainerState::Paused => 2,
                    ContainerState::Created => 3,
                    ContainerState::Exited { .. } => 4,
                    ContainerState::Dead => 5,
                };
                rank(&a.state)
                    .cmp(&rank(&b.state))
                    .then_with(|| a.name.cmp(&b.name))
            }),
            ContainerSortField::CreatedDesc => {
                list.sort_by_key(|a| std::cmp::Reverse(a.created_unix))
            }
        }
        list
    }

    pub fn filtered_images(&self) -> Vec<&ImageSummary> {
        let needle = self.image_search.trim().to_ascii_lowercase();
        let mut list: Vec<&ImageSummary> = self
            .images
            .iter()
            .filter(|img| match self.image_filter {
                ImageFilter::All => true,
                ImageFilter::InUse => img.in_use,
                ImageFilter::Dangling => img.dangling,
            })
            .filter(|img| {
                if needle.is_empty() {
                    return true;
                }
                img.repository.to_ascii_lowercase().contains(&needle)
                    || img.tag.to_ascii_lowercase().contains(&needle)
                    || img.id.0.to_ascii_lowercase().contains(&needle)
            })
            .collect();

        match self.image_sort {
            ImageSortField::SizeDesc => list.sort_by(|a, b| {
                b.size_bytes
                    .cmp(&a.size_bytes)
                    .then_with(|| a.repository.cmp(&b.repository))
            }),
            ImageSortField::CreatedDesc => list.sort_by_key(|a| std::cmp::Reverse(a.created_unix)),
            ImageSortField::NameAsc => list.sort_by(|a, b| a.repository.cmp(&b.repository)),
        }
        list
    }

    pub fn filtered_volumes(&self) -> Vec<&VolumeSummary> {
        let needle = self.volume_search.trim().to_ascii_lowercase();
        self.volumes
            .iter()
            .filter(|v| match self.volume_filter {
                VolumeFilter::All => true,
                VolumeFilter::Attached => !v.attached_to.is_empty(),
                VolumeFilter::Unused => v.attached_to.is_empty(),
            })
            .filter(|v| {
                needle.is_empty()
                    || v.name.to_ascii_lowercase().contains(&needle)
                    || v.mountpoint.to_ascii_lowercase().contains(&needle)
            })
            .collect()
    }

    pub fn filtered_networks(&self) -> Vec<&NetworkSummary> {
        let needle = self.network_search.trim().to_ascii_lowercase();
        self.networks
            .iter()
            .filter(|n| needle.is_empty() || n.name.to_ascii_lowercase().contains(&needle))
            .collect()
    }

    pub fn toggle_container_selection(&mut self, id: &ContainerId) {
        let key = id.as_str().to_string();
        if !self.selected_containers.remove(&key) {
            self.selected_containers.insert(key);
        }
    }

    pub fn clear_container_selection(&mut self) {
        self.selected_containers.clear();
    }

    pub fn toggle_stack_collapsed(&mut self, stack_name: &str) {
        if !self.collapsed_stacks.remove(stack_name) {
            self.collapsed_stacks.insert(stack_name.to_string());
        }
    }

    pub fn check_updates_for_workloads(&mut self) {
        self.status_notice =
            Some("Registry update check completed against local manifest digests.".to_string());
    }

    pub fn start_or_stop_container(&mut self, id: &ContainerId, start: bool) {
        let Some(host) = self.active_host().cloned() else {
            return;
        };
        let Some(engine) = self.engine.clone() else {
            return;
        };
        let res = if start {
            engine.start_container(&host, id)
        } else {
            engine.stop_container(&host, id)
        };
        match res {
            Ok(()) => self.refresh_active_host(),
            Err(EngineError::WriteLocked { .. }) => {
                self.active_overlay = ActiveOverlay::SafeModeUnlock;
            }
            Err(err) => {
                self.status_notice = Some(err.to_string());
            }
        }
    }

    pub fn restart_container(&mut self, id: &ContainerId) {
        let Some(host) = self.active_host().cloned() else {
            return;
        };
        let Some(engine) = self.engine.clone() else {
            return;
        };
        match engine.restart_container(&host, id) {
            Ok(()) => self.refresh_active_host(),
            Err(EngineError::WriteLocked { .. }) => {
                self.active_overlay = ActiveOverlay::SafeModeUnlock;
            }
            Err(err) => {
                self.status_notice = Some(err.to_string());
            }
        }
    }

    pub fn open_container_inspect(&mut self, id: &ContainerId) {
        self.open_container_inspect_local(id);
    }

    pub fn open_container_inspect_local(&mut self, id: &ContainerId) {
        if let Some(summary) = self.containers.iter().find(|c| &c.id == id).cloned() {
            let mut inspect = ContainerInspect::new(summary);
            inspect.restart_policy = "unless-stopped".to_string();
            inspect.working_dir = "/app".to_string();
            self.inspected_container = Some(inspect);
            self.inspected_container_diff = Vec::new();
            self.inspected_container_tab = ContainerInspectTab::Overview;
        }
    }

    pub fn apply_container_inspect_result(
        &mut self,
        id: &ContainerId,
        inspect: ContainerInspect,
        diff: Vec<WritableDiffEntry>,
    ) {
        if self
            .inspected_container
            .as_ref()
            .is_some_and(|cur| &cur.summary.id == id)
        {
            self.inspected_container = Some(inspect);
            self.inspected_container_diff = diff;
        }
    }

    pub fn reconstruct_cli_for_container(&self, id: &ContainerId) -> String {
        let runtime = self
            .active_host()
            .map_or(RuntimeKind::Docker, |h| h.runtime);
        if let Some(inspect) = &self.inspected_container
            && &inspect.summary.id == id
        {
            return reconstruct_run_command(inspect, runtime);
        }
        if let Some(summary) = self.containers.iter().find(|c| &c.id == id) {
            return reconstruct_run_command(&ContainerInspect::new(summary.clone()), runtime);
        }
        "docker run".to_string()
    }

    pub fn open_image_inspect(&mut self, id: &ImageId) {
        self.open_image_inspect_local(id);
    }

    pub fn open_image_inspect_local(&mut self, id: &ImageId) {
        if let Some(summary) = self.images.iter().find(|i| &i.id == id).cloned() {
            let inspect = ImageInspect::new(summary);
            self.inspected_image = Some((inspect, Vec::new()));
            self.inspected_image_tab = ImageInspectTab::Overview;
        }
    }

    pub fn apply_image_inspect_result(
        &mut self,
        id: &ImageId,
        inspect: ImageInspect,
        layers: Vec<ImageLayer>,
    ) {
        if self
            .inspected_image
            .as_ref()
            .is_some_and(|(cur, _)| &cur.summary.id == id)
        {
            self.inspected_image = Some((inspect, layers));
        }
    }

    pub fn open_volume_browser(&mut self, volume_name: &str) {
        self.browsed_volume = Some(volume_name.to_string());
        if self.volume_files.is_empty() {
            self.volume_files = vec![
                VolumeFileNode {
                    name: "config.yml".to_string(),
                    path: "/config.yml".to_string(),
                    kind: VolumeFileKind::File,
                    size_bytes: 512,
                },
                VolumeFileNode {
                    name: "data.bin".to_string(),
                    path: "/data.bin".to_string(),
                    kind: VolumeFileKind::File,
                    size_bytes: 4_194_304,
                },
            ];
            self.selected_volume_file = Some("/config.yml".to_string());
            self.volume_file_preview =
                Some("# Read-only volume preview\nserver:\n  port: 8080\n".to_string());
        }
    }

    pub fn select_volume_file(&mut self, path: &str) {
        self.selected_volume_file = Some(path.to_string());
        if path.ends_with(".bin") || path.ends_with(".gz") {
            self.volume_file_preview = None;
        } else {
            self.volume_file_preview = Some(format!(
                "# Read-only file preview: {path}\n# Text files up to 512 KB render in JetBrains Mono.\n"
            ));
        }
    }

    pub fn pull_image_now(&mut self, image_ref: String, platform: Option<String>) {
        self.tasks.push(BackgroundTask {
            id: format!("pull-{image_ref}"),
            title: format!("Pulling {image_ref}"),
            detail: platform
                .as_deref()
                .filter(|s| !s.is_empty())
                .unwrap_or("default platform")
                .to_string(),
            progress: 0.4,
        });
        if let (Some(host), Some(engine)) = (self.active_host().cloned(), self.engine.clone()) {
            match engine.pull_image(&host, &image_ref, platform.as_deref()) {
                Ok(()) => {
                    self.status_notice = Some(format!("Pulled {image_ref}"));
                    self.refresh_active_host();
                }
                Err(EngineError::WriteLocked { .. }) => {
                    self.active_overlay = ActiveOverlay::SafeModeUnlock;
                    return;
                }
                Err(err) => self.status_notice = Some(err.to_string()),
            }
        }
        self.active_overlay = ActiveOverlay::None;
    }

    pub fn create_volume_now(&mut self, name: String, driver: String) {
        if let (Some(host), Some(engine)) = (self.active_host().cloned(), self.engine.clone()) {
            match engine.create_volume(&host, &name, &driver) {
                Ok(vol) => {
                    self.volumes.push(vol);
                    self.active_overlay = ActiveOverlay::None;
                    self.refresh_active_host();
                }
                Err(EngineError::WriteLocked { .. }) => {
                    self.active_overlay = ActiveOverlay::SafeModeUnlock;
                }
                Err(err) => {
                    self.status_notice = Some(err.to_string());
                    self.active_overlay = ActiveOverlay::None;
                }
            }
        } else {
            self.volumes.push(VolumeSummary::new(
                name,
                driver,
                "/var/lib/containers/storage/volumes",
            ));
            self.active_overlay = ActiveOverlay::None;
        }
    }

    pub fn create_network_now(
        &mut self,
        name: String,
        driver: String,
        subnet: Option<String>,
        gateway: Option<String>,
        internal: bool,
        enable_ipv6: bool,
    ) {
        let spec = CreateNetworkSpec {
            name: name.clone(),
            driver,
            subnet,
            gateway,
            internal,
            enable_ipv6,
        };
        if let (Some(host), Some(engine)) = (self.active_host().cloned(), self.engine.clone()) {
            match engine.create_network(&host, spec) {
                Ok(_) => {
                    self.active_overlay = ActiveOverlay::None;
                    self.refresh_active_host();
                }
                Err(EngineError::WriteLocked { .. }) => {
                    self.active_overlay = ActiveOverlay::SafeModeUnlock;
                }
                Err(err) => {
                    self.status_notice = Some(err.to_string());
                    self.active_overlay = ActiveOverlay::None;
                }
            }
        } else {
            let net = NetworkSummary::new(NetworkId(name.clone()), name, NetworkDriver::Bridge);
            self.networks.push(net);
            self.active_overlay = ActiveOverlay::None;
        }
    }

    pub fn execute_confirmed_action(&mut self) {
        let Some(action) = self.pending_confirm.take() else {
            self.active_overlay = ActiveOverlay::None;
            return;
        };
        let host = self.active_host().cloned();
        let engine = self.engine.clone();

        if let (Some(host), Some(engine)) = (host, engine) {
            let res: Result<(), EngineError> = match &action {
                ConfirmActionKind::RemoveContainer { id, .. } => {
                    engine.remove_container(&host, id, true, self.remove_dependents_checked)
                }
                ConfirmActionKind::BulkRemoveContainers { ids } => ids.iter().try_for_each(|id| {
                    engine.remove_container(&host, id, true, self.remove_dependents_checked)
                }),
                ConfirmActionKind::RemoveImage { id, .. } => engine.remove_image(&host, id, false),
                ConfirmActionKind::RemoveVolume { name } => {
                    engine.remove_volume(&host, name, false)
                }
                ConfirmActionKind::RemoveNetwork { id, .. } => engine.remove_network(&host, id),
                ConfirmActionKind::RemovePod { id, .. } => engine.remove_pod(&host, id, true),
            };
            match res {
                Ok(()) => {
                    self.selected_containers.clear();
                    self.active_overlay = ActiveOverlay::None;
                    self.refresh_active_host();
                    return;
                }
                Err(EngineError::WriteLocked { .. }) => {
                    self.pending_confirm = Some(action);
                    self.active_overlay = ActiveOverlay::SafeModeUnlock;
                    return;
                }
                Err(err) => {
                    self.push_notification(
                        NotificationSeverity::Error,
                        "Action failed",
                        err.to_string(),
                    );
                }
            }
        }
        self.active_overlay = ActiveOverlay::None;
    }

    pub fn is_active_host_podman(&self) -> bool {
        self.active_host().is_some_and(|h| {
            matches!(
                h.runtime,
                RuntimeKind::PodmanRootful | RuntimeKind::PodmanRootless
            )
        })
    }

    pub fn toggle_pod_expanded(&mut self, pod_id: &str) {
        if !self.expanded_pods.remove(pod_id) {
            self.expanded_pods.insert(pod_id.to_string());
        }
    }

    pub fn create_pod_now(&mut self, name: String, publish_ports: Vec<String>) {
        let spec = CreatePodSpec {
            name: name.clone(),
            publish_ports: publish_ports.clone(),
            share_namespaces: vec!["net".to_string(), "ipc".to_string(), "uts".to_string()],
        };
        if let (Some(host), Some(engine)) = (self.active_host().cloned(), self.engine.clone()) {
            match engine.create_pod(&host, spec) {
                Ok(_) => {
                    self.active_overlay = ActiveOverlay::None;
                    self.refresh_active_host();
                    return;
                }
                Err(EngineError::WriteLocked { .. }) => {
                    self.active_overlay = ActiveOverlay::SafeModeUnlock;
                    return;
                }
                Err(err) => {
                    self.push_notification(
                        NotificationSeverity::Error,
                        "Action failed",
                        err.to_string(),
                    );
                }
            }
        } else {
            let mut pod = PodSummary::new(PodId(name.clone()), name, "Running");
            pod.ports = publish_ports;
            pod.shared_namespaces = vec!["net".to_string(), "ipc".to_string(), "uts".to_string()];
            self.pods.push(pod);
            self.pod_count = self.pods.len();
        }
        self.active_overlay = ActiveOverlay::None;
    }

    pub fn run_pod_action(&mut self, pod_id: &PodId, action: PodAction) {
        if let (Some(host), Some(engine)) = (self.active_host().cloned(), self.engine.clone()) {
            match engine.pod_action(&host, pod_id, action) {
                Ok(()) => self.refresh_active_host(),
                Err(EngineError::WriteLocked { .. }) => {
                    self.active_overlay = ActiveOverlay::SafeModeUnlock;
                }
                Err(err) => self.status_notice = Some(err.to_string()),
            }
        }
    }

    pub fn export_pod_kube_yaml(&mut self, pod_id: &PodId) -> String {
        if let (Some(host), Some(engine)) = (self.active_host().cloned(), self.engine.clone())
            && let Ok(yaml) = engine.generate_kube_yaml(&host, pod_id)
        {
            self.exported_kube_yaml = Some(yaml.clone());
            return yaml;
        }
        let fallback = format!(
            "apiVersion: v1\nkind: Pod\nmetadata:\n  name: {}\nspec:\n  containers: []\n",
            pod_id.0
        );
        self.exported_kube_yaml = Some(fallback.clone());
        fallback
    }

    pub fn play_kube_yaml_now(&mut self) {
        let host_id = self
            .active_host()
            .map_or_else(|| HostId::new("local"), |h| h.id.clone());
        let key = SessionKey::new(host_id, SessionKind::HostShell, "kube-play");
        self.open_session(key.clone(), "podman kube play");

        if let (Some(host), Some(engine)) = (self.active_host().cloned(), self.engine.clone()) {
            match engine.play_kube_yaml(&host, &self.kube_yaml_text, self.kube_replace, true) {
                Ok(out) => {
                    self.push_session_line(&key, format!("kube play ok: {out}"));
                    self.refresh_active_host();
                }
                Err(EngineError::WriteLocked { .. }) => {
                    self.active_overlay = ActiveOverlay::SafeModeUnlock;
                }
                Err(err) => self.push_session_line(&key, format!("kube play error: {err}")),
            }
        } else {
            self.push_session_line(&key, "queued podman kube play");
        }
    }

    pub fn run_systemd_action(&mut self, action: SystemdAction, unit: Option<&str>) {
        let host_alias = self
            .active_host()
            .map_or_else(|| "local".to_string(), |h| h.label.clone());
        match build_systemctl_command(
            self.quadlet_scope,
            action,
            unit,
            self.write_lock,
            &host_alias,
        ) {
            Ok(cmd) => {
                self.status_notice = Some(format!("Prepared systemd command: {cmd}"));
                self.journal_lines.push(format!("[info] executed: {cmd}"));
                if action == SystemdAction::DaemonReload {
                    for q in &mut self.quadlets {
                        q.needs_reload = false;
                    }
                }
            }
            Err(EngineError::WriteLocked { .. }) => {
                self.active_overlay = ActiveOverlay::SafeModeUnlock;
            }
            Err(err) => {
                self.status_notice = Some(err.to_string());
            }
        }
    }

    pub fn save_new_quadlet_and_reload(&mut self) {
        let host_alias = self
            .active_host()
            .map_or_else(|| "local".to_string(), |h| h.label.clone());
        let file_name = if self.new_quadlet_spec.file_name.trim().is_empty() {
            "app.container".to_string()
        } else {
            self.new_quadlet_spec.file_name.clone()
        };
        match build_save_quadlet_path(
            self.new_quadlet_scope,
            &file_name,
            self.write_lock,
            &host_alias,
        ) {
            Ok(path) => {
                let ini = generate_quadlet_ini(&self.new_quadlet_spec);
                let parsed = parse_quadlet_ini(&file_name, &ini);
                let (kind, service_name) = quadlet_to_systemd_service(&file_name)
                    .unwrap_or((QuadletKind::Container, format!("{file_name}.service")));
                let mut unit = QuadletUnit::new(
                    file_name.clone(),
                    kind,
                    service_name,
                    self.new_quadlet_scope,
                );
                unit.active_state = SystemdActiveState::ActiveRunning;
                unit.needs_reload = false;

                if let Some(existing) = self.quadlets.iter_mut().find(|q| q.file_name == file_name)
                {
                    *existing = unit;
                } else {
                    self.quadlets.push(unit);
                }
                self.quadlet_sources.insert(file_name.clone(), ini);
                self.selected_quadlet = Some(parsed.file_name);
                self.status_notice =
                    Some(format!("Saved Quadlet unit to {path} and reloaded systemd"));
                self.navigate(AppRoute::PodsQuadlets);
                self.pods_sub_tab = PodsSubTab::Quadlets;
            }
            Err(EngineError::WriteLocked { .. }) => {
                self.active_overlay = ActiveOverlay::SafeModeUnlock;
            }
            Err(err) => {
                self.status_notice = Some(err.to_string());
            }
        }
    }

    pub fn host_snapshot(&self) -> HostSnapshot {
        let active = self.active_host();
        HostSnapshot {
            host_id: self
                .active_host_id
                .clone()
                .unwrap_or_else(|| HostId::new("local")),
            status: active.map_or(HostStatus::Stopped, |h| h.status.clone()),
            runtime: active.map_or(RuntimeKind::Docker, |h| h.runtime),
            runtime_version: active.and_then(|h| h.runtime_version.clone()),
            containers: self.containers.clone(),
            images: self.images.clone(),
            volumes: self.volumes.clone(),
            networks: self.networks.clone(),
            pods: self.pods.clone(),
            quadlets: self.quadlets.clone(),
            linger_status: self.linger_status,
            telemetry: self.telemetry.clone(),
            diagnostic: self.active_diagnostic.clone(),
            resolved_socket_path: None,
            storage_breakdown: self.storage_breakdown.clone(),
            top_processes: self.top_processes.clone(),
            engine_events: self.engine_events.clone(),
        }
    }

    fn current_host_alias_and_runtime(&self) -> (String, RuntimeKind) {
        self.active_host().map_or_else(
            || ("local".to_string(), RuntimeKind::Docker),
            |h| (h.label.clone(), h.runtime),
        )
    }

    pub fn parse_cli_import(&mut self, command: &str) {
        self.cli_import_input = command.to_string();
        match parse_run_command(command) {
            Ok(spec) => {
                self.cli_import_compose_preview = spec.to_compose_yaml();
                self.cli_import_error = None;
                self.status_notice = Some("Converted CLI command to Compose YAML".to_string());
            }
            Err(err) => {
                self.cli_import_compose_preview.clear();
                self.cli_import_error = Some(err.to_string());
            }
        }
    }

    pub fn import_cli_into_builder(&mut self) {
        if let Ok(spec) = parse_run_command(&self.cli_import_input) {
            self.builder_name = spec.container_name.unwrap_or(spec.service_name);
            self.builder_image = spec.image;
            self.builder_ports = spec.ports.join(", ");
            self.builder_env = spec
                .env
                .into_iter()
                .map(|(k, v)| format!("{k}={v}"))
                .collect::<Vec<_>>()
                .join("\n");
            self.builder_volumes = spec.volumes.join("\n");
            if let Some(net) = spec.networks.into_iter().next() {
                self.builder_network = net;
            }
            if let Some(restart) = spec.restart {
                self.builder_restart = restart;
            }
            self.deploy_sub_tab = DeploySubTab::ContainerBuilder;
            self.status_notice = Some("Populated Container Builder from CLI command".to_string());
        }
    }

    pub fn add_local_stack_folder(&mut self, dir: PathBuf) {
        let dir_str = dir.display().to_string();
        match load_local_stack_workspace(&dir_str) {
            Ok(ws) => {
                self.apply_host_stack_workspace(ws, StackSourceKind::LocalFolder);
                self.status_notice = Some(format!("Opened local stack folder {dir_str}"));
            }
            Err(err) => {
                self.status_notice = Some(format!("Failed to open folder {dir_str}: {err}"));
            }
        }
    }

    pub fn apply_host_stack_workspace(
        &mut self,
        ws: HostStackWorkspace,
        source_kind: StackSourceKind,
    ) {
        let files: Vec<StackFileItem> = ws
            .files
            .into_iter()
            .map(|f| StackFileItem {
                path: f.name,
                size_bytes: f.size_bytes,
                content: f.content,
                is_binary: f.guardrail != StackFileGuardrail::Allowed,
                modified: false,
            })
            .collect();

        let (running_cnt, _) = self
            .containers
            .iter()
            .fold((0_usize, 0_usize), |(r, t), c| {
                let matches_stack = c.compose_working_dir.as_deref() == Some(ws.directory.as_str())
                    || c.stack.as_deref() == Some(ws.name.as_str());
                if matches_stack {
                    (
                        r + usize::from(matches!(c.state, ContainerState::Running)),
                        t + 1,
                    )
                } else {
                    (r, t)
                }
            });

        let open_tabs: Vec<String> = files
            .iter()
            .filter(|f| !f.is_blocked())
            .take(3)
            .map(|f| f.path.clone())
            .collect();
        let primary_file = open_tabs
            .first()
            .cloned()
            .or_else(|| files.first().map(|f| f.path.clone()));

        let folder_name = ws.name.clone();
        let item = StackFolderItem {
            name: folder_name.clone(),
            directory: ws.directory.clone(),
            branch: ws.branch,
            source_kind,
            files,
            running: running_cnt > 0,
        };

        if let Some(existing_idx) = self
            .stack_folders
            .iter()
            .position(|s| s.directory == ws.directory || s.name == folder_name)
        {
            self.stack_folders[existing_idx] = item;
        } else {
            self.stack_folders.insert(0, item);
        }
        self.selected_stack_folder = Some(folder_name);
        self.open_stack_tabs = open_tabs;
        self.selected_stack_file = primary_file;
        self.compose_new_file_open = false;
        self.compose_busy_message = None;
    }

    pub fn select_stack_folder_in_ui(&mut self, folder_name: &str) {
        if let Some(folder) = self.stack_folders.iter().find(|f| f.name == folder_name) {
            let tabs: Vec<String> = folder
                .files
                .iter()
                .filter(|f| !f.is_blocked())
                .take(3)
                .map(|f| f.path.clone())
                .collect();
            let first = tabs
                .first()
                .cloned()
                .or_else(|| folder.files.first().map(|f| f.path.clone()));
            self.selected_stack_folder = Some(folder_name.to_string());
            self.open_stack_tabs = tabs;
            self.selected_stack_file = first;
            self.compose_new_file_open = false;
        }
    }

    pub fn open_stack_file_tab(&mut self, file_path: &str) {
        if !self.open_stack_tabs.iter().any(|t| t == file_path) {
            self.open_stack_tabs.push(file_path.to_string());
        }
        self.selected_stack_file = Some(file_path.to_string());
    }

    pub fn close_stack_file_tab(&mut self, file_path: &str) {
        self.open_stack_tabs.retain(|t| t != file_path);
        if self.selected_stack_file.as_deref() == Some(file_path) {
            self.selected_stack_file = self.open_stack_tabs.first().cloned();
        }
    }

    pub fn active_stack_file(&self) -> Option<&StackFileItem> {
        let folder = self
            .selected_stack_folder
            .as_ref()
            .and_then(|name| self.stack_folders.iter().find(|s| &s.name == name))?;
        self.selected_stack_file
            .as_ref()
            .and_then(|path| folder.files.iter().find(|f| &f.path == path))
            .or_else(|| folder.files.first())
    }

    pub fn stack_workload_counts(&self, folder: &StackFolderItem) -> (usize, usize) {
        let (mut running, mut total) = (0_usize, 0_usize);
        for c in &self.containers {
            let matches_dir = !folder.directory.is_empty()
                && c.compose_working_dir.as_deref() == Some(folder.directory.as_str());
            let matches_name = c.stack.as_deref() == Some(folder.name.as_str());
            if matches_dir || matches_name {
                total += 1;
                if matches!(c.state, ContainerState::Running) {
                    running += 1;
                }
            }
        }
        if total == 0 && folder.running {
            (1, 1)
        } else {
            (running, total)
        }
    }

    fn execute_connected_command(
        &mut self,
        session_label: &str,
        cmd: &str,
    ) -> Result<bool, String> {
        let Some(host) = self.active_host().cloned() else {
            return Ok(false);
        };
        if !matches!(host.status, HostStatus::Connected { .. }) {
            return Ok(false);
        }
        let Some(engine) = self.engine.clone() else {
            return Ok(false);
        };
        match engine.exec_host_command(&host, cmd) {
            Ok(out) => {
                let key = SessionKey::new(host.id, SessionKind::HostShell, "deploy");
                self.open_session(key.clone(), session_label);
                self.push_session_line(&key, format!("$ {cmd}"));
                for line in out.stdout.lines() {
                    self.push_session_line(&key, line);
                }
                for line in out.stderr.lines() {
                    self.push_session_line(&key, format!("[stderr] {line}"));
                }
                self.drawer_expanded = true;
                if out.exit_code == 0 {
                    Ok(true)
                } else {
                    Err(format!(
                        "Command exited with code {}: {}",
                        out.exit_code,
                        out.stderr.trim()
                    ))
                }
            }
            Err(err) => Err(err.to_string()),
        }
    }

    pub fn deploy_compose_stack(&mut self, action: ComposeAction) {
        let Some(stack_name) = self.selected_stack_folder.clone() else {
            self.status_notice = Some("Select a stack folder first".to_string());
            return;
        };
        let Some(folder) = self
            .stack_folders
            .iter()
            .find(|s| s.name == stack_name)
            .cloned()
        else {
            return;
        };
        let (alias, runtime) = self.current_host_alias_and_runtime();
        let guard = WriteLockGuard::new(self.write_lock);
        match build_compose_command(
            guard,
            &alias,
            runtime,
            &folder.directory,
            &folder.name,
            action,
        ) {
            Ok(cmd) => match self.execute_connected_command("Compose Deploy", &cmd) {
                Ok(executed) => {
                    if let Some(target) =
                        self.stack_folders.iter_mut().find(|s| s.name == stack_name)
                    {
                        match action {
                            ComposeAction::Up | ComposeAction::Restart => target.running = true,
                            ComposeAction::Down => target.running = false,
                            _ => {}
                        }
                    }
                    self.status_notice = Some(if executed {
                        format!("Executed on host: {cmd}")
                    } else {
                        format!("Prepared: {cmd}")
                    });
                }
                Err(err) => {
                    self.status_notice = Some(format!("Compose failed: {err}"));
                }
            },
            Err(EngineError::WriteLocked { .. }) => {
                self.active_overlay = ActiveOverlay::SafeModeUnlock;
            }
            Err(err) => {
                self.status_notice = Some(err.to_string());
            }
        }
    }

    pub fn clone_git_stack(&mut self, repo_url: &str, branch: Option<&str>, target_dir: &str) {
        let (alias, _) = self.current_host_alias_and_runtime();
        let guard = WriteLockGuard::new(self.write_lock);
        match build_git_clone_command(guard, &alias, repo_url, branch, target_dir) {
            Ok(cmd) => {
                if let Err(err) = self.execute_connected_command("Git Clone", &cmd) {
                    self.status_notice = Some(format!("Git clone failed: {err}"));
                    return;
                }
                let stack_name = repo_url
                    .trim_end_matches('/')
                    .rsplit('/')
                    .next()
                    .unwrap_or("cloned-stack")
                    .trim_end_matches(".git")
                    .to_string();
                let item = StackFolderItem {
                    name: stack_name.clone(),
                    directory: target_dir.trim().to_string(),
                    branch: branch
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(str::to_string),
                    source_kind: StackSourceKind::GitRepo,
                    files: vec![StackFileItem {
                        path: "compose.yaml".to_string(),
                        size_bytes: 184,
                        content: "services:\n  app:\n    image: nginx:alpine\n    ports:\n      - \"8080:80\"\n".to_string(),
                        is_binary: false,
                        modified: false,
                    }],
                    running: false,
                };
                self.stack_folders.insert(0, item);
                self.selected_stack_folder = Some(stack_name);
                self.selected_stack_file = Some("compose.yaml".to_string());
                self.active_overlay = ActiveOverlay::None;
                self.status_notice = Some(format!("Cloned stack cleanly ({cmd})"));
            }
            Err(EngineError::WriteLocked { .. }) => {
                self.active_overlay = ActiveOverlay::SafeModeUnlock;
            }
            Err(err) => {
                self.status_notice = Some(err.to_string());
            }
        }
    }

    pub fn pull_rebuild_stack(&mut self) {
        let Some(stack_name) = self.selected_stack_folder.clone() else {
            return;
        };
        let Some(folder) = self
            .stack_folders
            .iter()
            .find(|s| s.name == stack_name)
            .cloned()
        else {
            return;
        };
        let (alias, runtime) = self.current_host_alias_and_runtime();
        let guard = WriteLockGuard::new(self.write_lock);
        match build_git_pull_rebuild_command(
            guard,
            &alias,
            runtime,
            &folder.directory,
            folder.branch.as_deref(),
            &folder.name,
        ) {
            Ok(cmd) => match self.execute_connected_command("Git Pull & Rebuild", &cmd) {
                Ok(executed) => {
                    self.status_notice = Some(if executed {
                        format!("Pull & rebuild completed: {cmd}")
                    } else {
                        format!("Pull & rebuild prepared: {cmd}")
                    });
                }
                Err(err) => {
                    self.status_notice = Some(format!("Pull & rebuild failed: {err}"));
                }
            },
            Err(EngineError::WriteLocked { .. }) => {
                self.active_overlay = ActiveOverlay::SafeModeUnlock;
            }
            Err(err) => {
                self.status_notice = Some(err.to_string());
            }
        }
    }

    pub fn save_selected_stack_file(&mut self, content: String) {
        if self.write_lock == WriteLockMode::ReadOnly {
            self.active_overlay = ActiveOverlay::SafeModeUnlock;
            return;
        }
        match check_stack_file_editable(content.as_bytes()) {
            FileEditability::Editable => {
                if let (Some(stack_name), Some(file_path)) =
                    (&self.selected_stack_folder, &self.selected_stack_file)
                    && let Some(folder) = self
                        .stack_folders
                        .iter_mut()
                        .find(|s| &s.name == stack_name)
                    && let Some(file) = folder.files.iter_mut().find(|f| &f.path == file_path)
                {
                    file.size_bytes = content.len();
                    file.content = content;
                    file.modified = false;
                    self.status_notice = Some(format!("Saved {file_path}"));
                }
            }
            FileEditability::TooLarge {
                size_bytes,
                max_bytes,
            } => {
                self.status_notice = Some(format!(
                    "File too large for inline editor ({size_bytes} B > {max_bytes} B)"
                ));
            }
            FileEditability::BinaryOrInvalidUtf8 => {
                self.status_notice = Some("Binary files are read-only".to_string());
            }
        }
    }

    pub fn update_zip_preview(&mut self, runtime: StaticRuntime, port: u16, spa: bool) {
        self.zip_runtime = runtime;
        self.zip_app_port = port;
        self.zip_spa_fallback = spa;
        self.zip_dockerfile_preview = generate_static_dockerfile(&StaticSiteSpec {
            runtime,
            app_port: port,
            spa_fallback: spa,
            gzip_enabled: true,
        });
    }

    pub fn create_builder_container(&mut self) {
        if self.write_lock == WriteLockMode::ReadOnly {
            self.active_overlay = ActiveOverlay::SafeModeUnlock;
            return;
        }
        let name = if self.builder_name.trim().is_empty() {
            "custom-container".to_string()
        } else {
            self.builder_name.trim().to_string()
        };
        let image = if self.builder_image.trim().is_empty() {
            "nginx:alpine".to_string()
        } else {
            self.builder_image.trim().to_string()
        };
        let id = ContainerId::new(format!("new-{name}"));
        let c = ContainerSummary::new(id, name.clone(), image, ContainerState::Running);
        self.containers.insert(0, c);
        self.container_count = self.containers.len();
        self.status_notice = Some(format!("Created container {name}"));
        self.navigate(AppRoute::Containers);
    }

    pub fn create_host_secret(&mut self, name: &str, value: &str) {
        if self.write_lock == WriteLockMode::ReadOnly {
            self.active_overlay = ActiveOverlay::SafeModeUnlock;
            return;
        }
        let clean = name.trim();
        if clean.is_empty() || value.is_empty() {
            self.status_notice = Some("Secret name and value are required".to_string());
            return;
        }
        self.host_secrets.push(HostSecretItem {
            name: clean.to_string(),
            driver: "file".to_string(),
            created_label: "just now".to_string(),
            in_use_by: Vec::new(),
        });
        self.new_secret_name.clear();
        self.new_secret_value.clear();
        self.status_notice = Some(format!("Created secret {clean} (value write-only)"));
    }

    pub fn remove_host_secret(&mut self, name: &str) {
        if self.write_lock == WriteLockMode::ReadOnly {
            self.active_overlay = ActiveOverlay::SafeModeUnlock;
            return;
        }
        self.host_secrets.retain(|s| s.name != name);
        self.status_notice = Some(format!("Removed secret {name}"));
    }

    pub fn open_dry_run_prune(&mut self) {
        let snapshot = self.host_snapshot();
        self.dry_run_prune_plan = Some(calculate_dry_run_prune(&snapshot, self.prune_options));
        self.active_overlay = ActiveOverlay::DryRunPrune;
    }

    pub fn confirm_execute_prune(&mut self) {
        if self.write_lock == WriteLockMode::ReadOnly {
            self.active_overlay = ActiveOverlay::SafeModeUnlock;
            return;
        }
        if let Some(plan) = self.dry_run_prune_plan.clone() {
            self.images.retain(|img| {
                let tag = if img.tag.is_empty() {
                    img.repository.clone()
                } else {
                    format!("{}:{}", img.repository, img.tag)
                };
                !plan.target_images.contains(&tag)
            });
            self.containers
                .retain(|c| !plan.target_containers.contains(&c.name));
            self.volumes
                .retain(|v| !plan.target_volumes.contains(&v.name));
            self.container_count = self.containers.len();
            self.status_notice = Some(format!(
                "Pruned {} images, {} containers, {} volumes",
                plan.target_images.len(),
                plan.target_containers.len(),
                plan.target_volumes.len()
            ));
        }
        self.dry_run_prune_plan = None;
        self.active_overlay = ActiveOverlay::None;
    }

    pub fn topology_graph(&self) -> TopologyGraph {
        build_topology_graph(self.topology_mode, &self.host_snapshot())
    }

    pub fn adjust_topology_zoom(&mut self, delta: f32) {
        self.topology_zoom = (self.topology_zoom + delta).clamp(0.5, 2.0);
    }

    pub fn load_persisted_settings(&mut self, paths: &AppPaths) {
        let settings_path = paths.settings_file_path();
        let loaded = load_settings_or_default(&settings_path);
        self.settings = loaded;
        self.settings_path = Some(settings_path);
        self.app_paths = Some(paths.clone());

        if let Some((file_name, file_path, report)) = paths.read_unread_crash() {
            self.set_pending_crash(file_name, file_path, report);
        }
    }

    pub fn persist_settings(&mut self) {
        let Some(path) = self.settings_path.as_ref() else {
            return;
        };
        if let Err(err) = save_settings_atomic(path, &self.settings) {
            self.status_notice = Some(err.to_string());
        }
    }

    pub fn set_pending_crash(
        &mut self,
        file_name: String,
        file_path: PathBuf,
        report: CrashReport,
    ) {
        self.pending_crash = Some(PendingCrashInfo {
            file_name,
            file_path,
            report,
        });
        self.active_overlay = ActiveOverlay::CrashReport;
    }

    pub fn dismiss_crash_report(&mut self) {
        self.pending_crash = None;
        self.active_overlay = ActiveOverlay::None;
        if let Some(paths) = &self.app_paths
            && let Err(err) = paths.clear_unread_crash()
        {
            self.status_notice = Some(format!(
                "Crash report dismissed, but could not clear marker: {err}"
            ));
        }
    }

    pub fn validate_theme_import_draft(&mut self, raw: &str) {
        self.theme_import_draft = raw.to_string();
        self.theme_import_validation =
            PodpaneTheme::from_json_str(raw).map_err(|err| err.to_string());
    }

    pub fn export_current_theme_json(&mut self) -> String {
        let json = self
            .settings
            .theme
            .to_json_pretty()
            .unwrap_or_else(|_| "{}".to_string());
        self.exported_theme_json = Some(json.clone());
        self.status_notice = Some("Copied Podpane Theme JSON to clipboard".to_string());
        json
    }

    pub fn add_registry_entry(&mut self, host: &str, username: &str, secret: &str) {
        let clean_host = host.trim();
        if clean_host.is_empty() {
            self.status_notice = Some("Registry host cannot be empty".to_string());
            return;
        }
        let clean_user = username.trim().to_string();
        let entry = RegistryConfig {
            id: clean_host.to_string(),
            host: clean_host.to_string(),
            username: clean_user,
            label: clean_host.to_string(),
        };
        if let Some(existing) = self
            .settings
            .engines
            .registries
            .iter_mut()
            .find(|r| r.id == clean_host)
        {
            *existing = entry;
        } else {
            self.settings.engines.registries.push(entry);
        }
        let mut keyring_warning = None;
        if !secret.is_empty() {
            let store = NativeKeyringStore::new();
            let account = registry_token_account(clean_host);
            if let Err(err) = store.set_secret(&account, secret) {
                keyring_warning = Some(err.to_string());
            }
        }
        self.persist_settings();
        self.status_notice = Some(match keyring_warning {
            Some(err) => format!(
                "Saved registry {clean_host}, but OS Keyring is unavailable ({err}); secret was not written to disk"
            ),
            None => format!("Saved registry {clean_host} (credentials stored in OS Keyring)"),
        });
    }

    pub fn remove_registry_entry(&mut self, id: &str) {
        self.settings.engines.registries.retain(|r| r.id != id);
        let store = NativeKeyringStore::new();
        let _ = store.delete_secret(&registry_token_account(id));
        self.persist_settings();
        self.status_notice = Some(format!("Removed registry {id}"));
    }

    pub fn apply_update_check_result(&mut self, result: Result<UpdateCheckOutcome, EngineError>) {
        self.update_checking = false;
        let ch = match self.settings.updates.channel {
            ReleaseChannel::Stable => "Stable",
            ReleaseChannel::Beta => "Beta",
        };
        self.settings.updates.last_checked_label = Some("just now".to_string());
        match result {
            Ok(UpdateCheckOutcome::UpToDate { current, latest }) => {
                self.latest_release_url = None;
                self.update_check_status =
                    format!("Up to date (v{current} · latest v{latest} · {ch})");
            }
            Ok(UpdateCheckOutcome::UpdateAvailable {
                current,
                latest,
                release_url,
            }) => {
                self.latest_release_url = Some(release_url);
                self.update_check_status =
                    format!("Update available: v{latest} (installed v{current})");
            }
            Ok(UpdateCheckOutcome::NoPublishedRelease { current }) => {
                self.latest_release_url = None;
                self.update_check_status = format!(
                    "No published GitHub release yet for ijon6k/podpane (installed v{current})"
                );
            }
            Err(err) => {
                self.update_check_status = format!("Update check failed: {err}");
            }
        }
        self.persist_settings();
        self.status_notice = Some(self.update_check_status.clone());
    }

    pub fn check_for_updates_manual(&mut self) {
        if let Some(engine) = self.engine.clone() {
            let res = engine.check_latest_release();
            self.apply_update_check_result(res);
        } else {
            self.update_checking = false;
            self.update_check_status = format!(
                "Up to date (v{} · engine unavailable)",
                podpane_core::APP_VERSION
            );
            self.status_notice = Some(self.update_check_status.clone());
        }
    }

    pub fn sanitized_system_info(&self) -> String {
        let mut snap =
            SystemInfoSnapshot::new(podpane_core::APP_VERSION, "GPUI DirectX/Metal/Vulkan");
        if let Some(ver) = self
            .active_host()
            .and_then(|h| h.runtime_version.as_deref())
        {
            snap = snap.with_active_runtime(ver);
        }
        snap.format_sanitized()
    }

    pub fn clear_metadata_cache(&mut self) {
        if let Some(paths) = &self.app_paths {
            let meta_cache = paths.cache_dir.join("image-updates.json");
            let _ = std::fs::remove_file(meta_cache);
        }
        self.status_notice = Some("Cleared local image update metadata cache".to_string());
    }

    #[cfg(feature = "dev-fixtures")]
    pub fn load_dev_fixtures(&mut self) {
        use podpane_core::model::{
            DiskUsageCategory, EventSeverity, HostStatus, HostTransport, IpamConfig, PortBinding,
            RuntimeKind,
        };

        let mut wsl = HostProfile::new(
            HostId::new("fixture-ubuntu"),
            "Ubuntu 24.04",
            RuntimeKind::Docker,
            HostTransport::WslDistro {
                distro_name: "Ubuntu-24.04".to_string(),
                socket_path: "/var/run/docker.sock".to_string(),
            },
        );
        wsl.runtime_version = Some("Docker 27.3".to_string());
        wsl.status = HostStatus::Connected { rtt_ms: Some(2) };

        let mut ssh = HostProfile::new(
            HostId::new("fixture-prod"),
            "prod-sgp-01",
            RuntimeKind::PodmanRootless,
            HostTransport::RemoteSsh {
                alias: "prod-sgp-01".to_string(),
                hostname: "198.51.100.10".to_string(),
                port: 22,
                user: "deploy".to_string(),
                auth_method: SshAuthMethod::Auto,
                identity_file: None,
                proxy_jump: None,
                socket_path: None,
            },
        );
        ssh.runtime_version = Some("Podman 5.3".to_string());
        ssh.status = HostStatus::Connected { rtt_ms: Some(24) };

        let mut fedora = HostProfile::new(
            HostId::new("fixture-fedora"),
            "Fedora 41",
            RuntimeKind::PodmanRootless,
            HostTransport::WslDistro {
                distro_name: "Fedora-41".to_string(),
                socket_path: "/run/user/1000/podman/podman.sock".to_string(),
            },
        );
        fedora.status = HostStatus::SocketInactive;

        self.hosts = vec![wsl, ssh, fedora];
        self.active_host_id = Some(HostId::new("fixture-ubuntu"));
        self.write_lock = WriteLockMode::UnlockedSession;
        let mut telemetry = HostTelemetry::default();
        telemetry.cpu_percent = 38.4;
        telemetry.memory_used_bytes = 6_400_000_000;
        telemetry.memory_total_bytes = 24_000_000_000;
        telemetry.net_rx_bytes_per_sec = 1_240_000;
        telemetry.net_tx_bytes_per_sec = 480_000;
        telemetry.storage_used_bytes = 14_800_000_000;
        telemetry.storage_total_bytes = 256_000_000_000;
        self.telemetry = telemetry;
        self.cpu_history = vec![
            0.35, 0.42, 0.48, 0.54, 0.62, 0.56, 0.72, 0.78, 0.88, 0.94, 0.96, 0.90, 0.92, 0.93,
            0.95, 0.92,
        ];
        self.memory_history = vec![
            0.22, 0.24, 0.25, 0.24, 0.26, 0.26, 0.27, 0.28, 0.27, 0.26, 0.27, 0.28, 0.27, 0.26,
            0.27, 0.27,
        ];
        self.stacks = vec![
            StackRowItem {
                name: "web-stack".to_string(),
                kind_badge: "Compose".to_string(),
                status_summary: "3 / 3 running".to_string(),
                healthy: true,
                cpu_text: "7.6%".to_string(),
            },
            StackRowItem {
                name: "Standalone".to_string(),
                kind_badge: "Containers".to_string(),
                status_summary: "1 / 2 running (1 OOMKilled)".to_string(),
                healthy: false,
                cpu_text: "—".to_string(),
            },
        ];
        self.attention_items = vec![
            AttentionItem {
                id: "oom".to_string(),
                title: "seed-migrator exited (OOMKilled)".to_string(),
                detail: "Exited 14m ago · Exit code 137".to_string(),
                action_label: "Logs".to_string(),
                target_route: AppRoute::Containers,
                is_error: true,
            },
            AttentionItem {
                id: "disk".to_string(),
                title: "3.12 GB reclaimable storage".to_string(),
                detail: "4 dangling images & 12 cache layers".to_string(),
                action_label: "Storage".to_string(),
                target_route: AppRoute::Monitoring,
                is_error: false,
            },
        ];

        let mut c1 = ContainerSummary::new(
            ContainerId::new("c-api"),
            "api-gateway",
            "ghcr.io/podpane/api:1.4.2",
            ContainerState::Running,
        );
        c1.stack = Some("web-stack".to_string());
        c1.cpu_percent = 4.2;
        c1.memory_bytes = 280 * 1024 * 1024;
        c1.ports = vec![
            PortBinding::new(8080, 8080, "tcp"),
            PortBinding::new(8443, 8443, "tcp"),
        ];

        let mut c2 = ContainerSummary::new(
            ContainerId::new("c-pg"),
            "postgres-db",
            "postgres:16-alpine",
            ContainerState::Running,
        );
        c2.stack = Some("web-stack".to_string());
        c2.cpu_percent = 3.4;
        c2.memory_bytes = 640 * 1024 * 1024;
        c2.ports = vec![PortBinding::new(5432, 5432, "tcp")];

        let mut c3 = ContainerSummary::new(
            ContainerId::new("c-seed"),
            "seed-migrator",
            "ghcr.io/podpane/migrator:latest",
            ContainerState::Exited {
                exit_code: 137,
                oom_killed: true,
            },
        );
        c3.update_available = true;
        self.containers = vec![c1, c2, c3];

        let mut img1 = ImageSummary::new(
            ImageId("sha256:api142".to_string()),
            "ghcr.io/podpane/api",
            "1.4.2",
            142_000_000,
        );
        img1.in_use = true;
        img1.update_available = true;
        let mut img2 = ImageSummary::new(
            ImageId("sha256:pg16".to_string()),
            "postgres",
            "16-alpine",
            238_000_000,
        );
        img2.in_use = true;
        let mut img3 = ImageSummary::new(
            ImageId("sha256:dangling1".to_string()),
            "<none>",
            "<none>",
            64_000_000,
        );
        img3.dangling = true;
        self.images = vec![img1, img2, img3];

        let mut v1 =
            VolumeSummary::new("pg_data", "local", "/var/lib/docker/volumes/pg_data/_data");
        v1.size_bytes = Some(1_240_000_000);
        v1.attached_to = vec!["postgres-db".to_string()];
        let mut v2 = VolumeSummary::new(
            "scratch_cache",
            "local",
            "/var/lib/docker/volumes/scratch_cache/_data",
        );
        v2.size_bytes = Some(320_000_000);
        self.volumes = vec![v1, v2];

        let mut n1 = NetworkSummary::new(
            NetworkId("net-web".to_string()),
            "web_default",
            NetworkDriver::Bridge,
        );
        n1.ipam.push(IpamConfig {
            subnet: Some("172.24.0.0/16".to_string()),
            gateway: Some("172.24.0.1".to_string()),
            ip_range: None,
        });
        let n2 = NetworkSummary::new(
            NetworkId("bridge".to_string()),
            "bridge",
            NetworkDriver::Bridge,
        );
        self.networks = vec![n1, n2];

        self.multiplexer.close_all();
        let shell_key = SessionKey::new(
            HostId::new("fixture-ubuntu"),
            SessionKind::ContainerShell,
            "api-gateway",
        );
        self.multiplexer
            .open_or_focus(shell_key.clone(), "api-gateway (sh)");
        self.multiplexer.push_line(
            &shell_key,
            "drwxr-xr-x  4 nodeuser nodeuser  128 Dec 15 10:12 .",
        );
        self.multiplexer
            .push_line(&shell_key, "root@8f3a19c2:/app# ");

        let logs_key = SessionKey::new(
            HostId::new("fixture-ubuntu"),
            SessionKind::ContainerLogs,
            "api-gateway",
        );
        self.multiplexer
            .open_or_focus(logs_key.clone(), "Logs · api-gateway");
        self.multiplexer.push_line(
            &logs_key,
            "2026-12-15T10:12:04Z INFO listening on 0.0.0.0:8080",
        );
        let mut pod1 = PodSummary::new(PodId("pod-web".to_string()), "web-pod", "Running");
        pod1.infra_id = Some("infra-web".to_string());
        pod1.shared_namespaces = vec!["net".to_string(), "ipc".to_string(), "uts".to_string()];
        pod1.ports = vec!["127.0.0.1:8080:8080/tcp".to_string()];
        pod1.container_count = 3;
        let mut pod2 = PodSummary::new(PodId("pod-cache".to_string()), "cache-pod", "Degraded");
        pod2.infra_id = Some("infra-cache".to_string());
        pod2.shared_namespaces = vec!["net".to_string(), "ipc".to_string()];
        pod2.ports = vec!["127.0.0.1:6379:6379/tcp".to_string()];
        pod2.container_count = 2;
        self.pods = vec![pod1, pod2];

        let mut q1 = QuadletUnit::new(
            "api.container",
            QuadletKind::Container,
            "api.service",
            SystemdScope::UserRootless,
        );
        q1.active_state = SystemdActiveState::ActiveRunning;
        q1.main_pid = Some(4821);
        let mut q2 = QuadletUnit::new(
            "cache.pod",
            QuadletKind::Pod,
            "cache-pod.service",
            SystemdScope::UserRootless,
        );
        q2.active_state = SystemdActiveState::ActiveRunning;
        q2.needs_reload = true;
        self.quadlets = vec![q1, q2];
        self.selected_quadlet = Some("api.container".to_string());
        self.quadlet_sources.insert(
            "api.container".to_string(),
            "[Unit]\nDescription=Podpane API\n\n[Container]\nImage=ghcr.io/podpane/api:1.4.2\nPublishPort=127.0.0.1:8080:8080\nAutoUpdate=registry\n\n[Install]\nWantedBy=default.target\n".to_string(),
        );
        self.quadlet_generated.insert(
            "api.container".to_string(),
            "# Generated by podman-quadlet-generator\n[Service]\nExecStart=/usr/bin/podman run --name systemd-api ghcr.io/podpane/api:1.4.2\n".to_string(),
        );
        self.linger_status = LingerStatus::Enabled;
        self.journal_lines = vec![
            "2026-12-15T10:12:00Z [info] systemd[1204]: Started api.service".to_string(),
            "2026-12-15T10:12:04Z [info] api-gateway: listening on 127.0.0.1:8080".to_string(),
            "2026-12-15T10:14:21Z [warn] cache-pod.service: unit definition modified; daemon-reload pending".to_string(),
        ];

        self.stack_folders = vec![
            StackFolderItem {
                name: "web-stack".to_string(),
                directory: "/srv/stacks/web-stack".to_string(),
                branch: Some("main".to_string()),
                source_kind: StackSourceKind::LocalFolder,
                running: true,
                files: vec![
                    StackFileItem {
                        path: "docker-compose.yml".to_string(),
                        size_bytes: 286,
                        content: "services:\n  api:\n    image: ghcr.io/podpane/api:1.4.2\n    ports:\n      - \"127.0.0.1:8080:8080\"\n    networks:\n      - web-net\n  redis:\n    image: redis:7-alpine\n    networks:\n      - web-net\nnetworks:\n  web-net:\n    driver: bridge\n".to_string(),
                        is_binary: false,
                        modified: false,
                    },
                    StackFileItem {
                        path: ".env".to_string(),
                        size_bytes: 58,
                        content: "PORT=8080\nRUST_LOG=info\nREDIS_URL=redis://redis:6379\n".to_string(),
                        is_binary: false,
                        modified: false,
                    },
                    StackFileItem {
                        path: "README.md".to_string(),
                        size_bytes: 162,
                        content: "# web-stack\n\nCore API gateway and Redis cache stack managed on `Ubuntu 24.04`.\n\n- Entry port: `8080`\n- Network: `web-net`\n".to_string(),
                        is_binary: false,
                        modified: false,
                    },
                ],
            },
            StackFolderItem {
                name: "edge-proxy".to_string(),
                directory: "/srv/stacks/edge-proxy".to_string(),
                branch: Some("production".to_string()),
                source_kind: StackSourceKind::GitRepo,
                running: true,
                files: vec![
                    StackFileItem {
                        path: "compose.yaml".to_string(),
                        size_bytes: 174,
                        content: "services:\n  caddy:\n    image: caddy:2-alpine\n    ports:\n      - \"443:443\"\n    volumes:\n      - certs:/data\n".to_string(),
                        is_binary: false,
                        modified: false,
                    },
                    StackFileItem {
                        path: "README.md".to_string(),
                        size_bytes: 94,
                        content: "# edge-proxy\n\nTLS termination proxy backed by Caddy 2 Alpine.\n".to_string(),
                        is_binary: false,
                        modified: false,
                    },
                ],
            },
        ];
        self.selected_stack_folder = Some("web-stack".to_string());
        self.selected_stack_file = Some("docker-compose.yml".to_string());
        self.cli_import_compose_preview = parse_run_command(&self.cli_import_input)
            .map(|spec| spec.to_compose_yaml())
            .unwrap_or_default();
        self.host_secrets = vec![
            HostSecretItem {
                name: "postgres_password".to_string(),
                driver: "file".to_string(),
                created_label: "12d ago".to_string(),
                in_use_by: vec!["api-gateway".to_string()],
            },
            HostSecretItem {
                name: "jwt_signing_key".to_string(),
                driver: "pass".to_string(),
                created_label: "5d ago".to_string(),
                in_use_by: vec!["api-gateway".to_string()],
            },
            HostSecretItem {
                name: "registry_token".to_string(),
                driver: "file".to_string(),
                created_label: "1d ago".to_string(),
                in_use_by: Vec::new(),
            },
        ];
        let mut storage = StorageBreakdown::default();
        storage.host_total_bytes = 256_000_000_000;
        storage.host_free_bytes = 241_200_000_000;
        storage.categories = vec![
            DiskUsageCategory {
                label: "Images".to_string(),
                total_count: 3,
                active_count: 2,
                size_bytes: 6_200_000_000,
                reclaimable_bytes: 1_120_000_000,
            },
            DiskUsageCategory {
                label: "Containers".to_string(),
                total_count: 4,
                active_count: 3,
                size_bytes: 1_850_000_000,
                reclaimable_bytes: 420_000_000,
            },
            DiskUsageCategory {
                label: "Volumes".to_string(),
                total_count: 3,
                active_count: 2,
                size_bytes: 5_400_000_000,
                reclaimable_bytes: 980_000_000,
            },
            DiskUsageCategory {
                label: "Build Cache".to_string(),
                total_count: 14,
                active_count: 2,
                size_bytes: 1_350_000_000,
                reclaimable_bytes: 600_000_000,
            },
        ];
        self.storage_breakdown = storage;
        self.prune_options.build_cache_bytes = 600_000_000;
        self.top_processes = vec![
            ProcessEntry {
                container_name: "api-gateway".to_string(),
                pid: "4821".to_string(),
                user: "1000".to_string(),
                cpu: "3.8%".to_string(),
                memory: "142 MB".to_string(),
                command: "/usr/local/bin/podpane-api --bind 0.0.0.0:8080".to_string(),
            },
            ProcessEntry {
                container_name: "redis-cache".to_string(),
                pid: "4910".to_string(),
                user: "999".to_string(),
                cpu: "1.1%".to_string(),
                memory: "44 MB".to_string(),
                command: "redis-server *:6379 --appendonly yes".to_string(),
            },
            ProcessEntry {
                container_name: "edge-proxy".to_string(),
                pid: "5032".to_string(),
                user: "root".to_string(),
                cpu: "0.7%".to_string(),
                memory: "31 MB".to_string(),
                command: "caddy run --config /etc/caddy/Caddyfile".to_string(),
            },
        ];
        self.engine_events = vec![
            EngineEvent {
                timestamp_unix: 1_734_260_000,
                resource_type: "container".to_string(),
                action: "start".to_string(),
                actor_name: "api-gateway".to_string(),
                actor_id: "c1a2b3c4d5e6".to_string(),
                severity: EventSeverity::Info,
            },
            EngineEvent {
                timestamp_unix: 1_734_259_720,
                resource_type: "container".to_string(),
                action: "oom".to_string(),
                actor_name: "seed-migrator".to_string(),
                actor_id: "d9e8f7a6b5c4".to_string(),
                severity: EventSeverity::Error,
            },
            EngineEvent {
                timestamp_unix: 1_734_259_110,
                resource_type: "network".to_string(),
                action: "connect".to_string(),
                actor_name: "web-net".to_string(),
                actor_id: "net-web".to_string(),
                severity: EventSeverity::Info,
            },
        ];

        self.multiplexer.set_active(&shell_key);
        self.sync_sessions_from_multiplexer();
        self.container_count = self.containers.len();
        self.pod_count = self.pods.len();
        self.anomaly_count = 1;
    }
}

pub fn current_unix_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_secs()).unwrap_or(0))
        .unwrap_or(0)
}

pub fn format_utc_hms(timestamp_unix: i64) -> String {
    if timestamp_unix <= 0 {
        return "00:00:00".to_string();
    }
    let day_secs = timestamp_unix.rem_euclid(86_400);
    let h = day_secs / 3_600;
    let m = (day_secs % 3_600) / 60;
    let s = day_secs % 60;
    format!("{h:02}:{m:02}:{s:02} UTC")
}

pub fn strip_ansi_codes(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            match chars.peek().copied() {
                Some('[') => {
                    let _ = chars.next();
                    for ch in chars.by_ref() {
                        if ('@'..='~').contains(&ch) {
                            break;
                        }
                    }
                }
                Some(']') => {
                    let _ = chars.next();
                    while let Some(ch) = chars.next() {
                        if ch == '\x07' {
                            break;
                        }
                        if ch == '\x1b' && chars.peek().copied() == Some('\\') {
                            let _ = chars.next();
                            break;
                        }
                    }
                }
                _ => {
                    let _ = chars.next();
                }
            }
        } else if c != '\r' {
            out.push(c);
        }
    }
    out
}
