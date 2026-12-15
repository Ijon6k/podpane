use podpane_core::model::{HostId, HostProfile, HostTelemetry};
use podpane_core::safety::WriteLockMode;
use podpane_platform::discovery::discover_local_hosts;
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
pub struct DrawerSession {
    pub id: String,
    pub title: String,
    pub kind: DrawerSessionKind,
    pub lines: Vec<String>,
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
pub enum ActiveOverlay {
    None,
    CommandPalette,
    HostSwitcher,
    ConnectHost,
    SafeModeUnlock,
    Activity,
}

#[derive(Debug, Clone)]
pub struct AppState {
    pub active_route: AppRoute,
    pub sidebar_collapsed: bool,
    pub drawer_expanded: bool,
    pub drawer_height: f32,
    pub hosts: Vec<HostProfile>,
    pub active_host_id: Option<HostId>,
    pub write_lock: WriteLockMode,
    pub telemetry: HostTelemetry,
    pub cpu_history: Vec<f32>,
    pub stacks: Vec<StackRowItem>,
    pub attention_items: Vec<AttentionItem>,
    pub sessions: Vec<DrawerSession>,
    pub active_session_id: Option<String>,
    pub tasks: Vec<BackgroundTask>,
    pub active_overlay: ActiveOverlay,
    pub connect_mode: ConnectHostMode,
    pub ssh_config_path_label: String,
    pub discovered_ssh_hosts: Vec<SshHostEntry>,
    pub container_count: usize,
    pub pod_count: usize,
    pub anomaly_count: usize,
    pub status_notice: Option<String>,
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

        Self {
            active_route: AppRoute::Home,
            sidebar_collapsed: false,
            drawer_expanded: false,
            drawer_height: 214.0,
            hosts,
            active_host_id,
            write_lock: WriteLockMode::ReadOnly,
            telemetry: HostTelemetry::default(),
            cpu_history: Vec::new(),
            stacks: Vec::new(),
            attention_items: Vec::new(),
            sessions: Vec::new(),
            active_session_id: None,
            tasks: Vec::new(),
            active_overlay: ActiveOverlay::None,
            connect_mode: ConnectHostMode::RemoteSsh,
            ssh_config_path_label,
            discovered_ssh_hosts,
            container_count: 0,
            pod_count: 0,
            anomaly_count: 0,
            status_notice: None,
        }
    }

    pub fn active_host(&self) -> Option<&HostProfile> {
        let id = self.active_host_id.as_ref()?;
        self.hosts.iter().find(|h| &h.id == id)
    }

    pub fn select_host(&mut self, id: HostId) {
        if let Some(host) = self.hosts.iter().find(|h| h.id == id) {
            self.write_lock = if host.safe_mode_default {
                WriteLockMode::ReadOnly
            } else {
                WriteLockMode::UnlockedSession
            };
            self.active_host_id = Some(id);
            self.active_overlay = ActiveOverlay::None;
        }
    }

    pub fn navigate(&mut self, route: AppRoute) {
        self.active_route = route;
        self.active_overlay = ActiveOverlay::None;
    }

    pub fn toggle_sidebar(&mut self) {
        self.sidebar_collapsed = !self.sidebar_collapsed;
    }

    pub fn toggle_drawer(&mut self) {
        self.drawer_expanded = !self.drawer_expanded;
    }

    pub fn close_overlay(&mut self) {
        self.active_overlay = ActiveOverlay::None;
    }

    pub fn unlock_safe_mode(&mut self) {
        self.write_lock = WriteLockMode::UnlockedSession;
        self.active_overlay = ActiveOverlay::None;
    }

    pub fn lock_safe_mode(&mut self) {
        self.write_lock = WriteLockMode::ReadOnly;
        self.active_overlay = ActiveOverlay::None;
    }

    pub fn close_session(&mut self, id: &str) {
        self.sessions.retain(|s| s.id != id);
        if self.active_session_id.as_deref() == Some(id) {
            self.active_session_id = self.sessions.first().map(|s| s.id.clone());
        }
    }

    pub fn close_all_sessions(&mut self) {
        self.sessions.clear();
        self.active_session_id = None;
    }

    pub fn add_ssh_host(&mut self, alias: String, hostname: String, port: u16, user: String) {
        use podpane_core::model::{HostStatus, HostTransport, RuntimeKind};
        let id = HostId::new(format!("ssh:{alias}"));
        let mut profile = HostProfile::new(
            id.clone(),
            alias.clone(),
            RuntimeKind::Docker,
            HostTransport::RemoteSsh {
                alias,
                hostname,
                port,
                user,
                identity_file: None,
                proxy_jump: None,
                socket_path: None,
            },
        );
        profile.status = HostStatus::Connected { rtt_ms: Some(18) };
        self.hosts.push(profile);
        self.select_host(id);
    }

    #[cfg(feature = "dev-fixtures")]
    pub fn load_dev_fixtures(&mut self) {
        use podpane_core::model::{HostStatus, HostTransport, RuntimeKind};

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
        self.sessions = vec![
            DrawerSession {
                id: "sess-1".to_string(),
                title: "api-gateway (sh)".to_string(),
                kind: DrawerSessionKind::Terminal,
                lines: vec![
                    "drwxr-xr-x  4 nodeuser nodeuser  128 Dec 15 10:12 .".to_string(),
                    "root@8f3a19c2:/app# ".to_string(),
                ],
            },
            DrawerSession {
                id: "sess-2".to_string(),
                title: "Logs · api-gateway".to_string(),
                kind: DrawerSessionKind::Logs,
                lines: vec!["2026-12-15T10:12:04Z INFO listening on 0.0.0.0:8080".to_string()],
            },
        ];
        self.active_session_id = Some("sess-1".to_string());
        self.container_count = 6;
        self.pod_count = 2;
        self.anomaly_count = 1;
    }
}
