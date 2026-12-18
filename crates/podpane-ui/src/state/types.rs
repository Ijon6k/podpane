use std::path::PathBuf;

use podpane_core::diagnostics::CrashReport;
use podpane_core::model::{ContainerId, ImageId, NetworkId, PodId};
use podpane_engine::classify_stack_file;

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
    Unused,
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
    EditHost,
    SshPasswordPrompt,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PendingContainerOp {
    Starting,
    Stopping,
    Restarting,
    Removing,
}

impl PendingContainerOp {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Starting => "Starting...",
            Self::Stopping => "Stopping...",
            Self::Restarting => "Restarting...",
            Self::Removing => "Removing...",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastKind {
    InProgress,
    Success,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToastItem {
    pub id: String,
    pub kind: ToastKind,
    pub title: String,
    pub detail: Option<String>,
    pub created_unix: i64,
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
