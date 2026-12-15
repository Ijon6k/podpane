use std::collections::BTreeMap;
use std::sync::Arc;

use podpane_core::model::{
    ContainerState, DiagnosticError, HostId, HostProfile, HostStatus, HostTelemetry, HostTransport,
    RuntimeKind,
};
use podpane_core::safety::WriteLockMode;
use podpane_engine::{
    EngineError, EngineManager, HostKeyPromptInfo, HostSnapshot, SessionKey, SessionKind,
    SessionMultiplexer, diagnose_error,
};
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
pub struct DrawerEnvRow {
    pub key: String,
    pub display_value: String,
    pub is_secret: bool,
    pub revealed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DrawerSession {
    pub id: String,
    pub title: String,
    pub kind: DrawerSessionKind,
    pub lines: Vec<String>,
    pub paused: bool,
    pub follow: bool,
    pub env_rows: Vec<DrawerEnvRow>,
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
    EngineError,
    HostKeyTrust,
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
    pub active_diagnostic: Option<DiagnosticError>,
    pub pending_host_key: Option<HostKeyPromptInfo>,
    pub multiplexer: SessionMultiplexer,
    pub engine: Option<Arc<EngineManager>>,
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
            active_diagnostic: None,
            pending_host_key: None,
            multiplexer: SessionMultiplexer::default(),
            engine,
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
            .map(|s| DrawerSession {
                id: s.key.slug(),
                title: s.title.clone(),
                kind: match s.key.kind {
                    SessionKind::ContainerShell => DrawerSessionKind::Terminal,
                    SessionKind::ContainerLogs => DrawerSessionKind::Logs,
                    SessionKind::StackLogs => DrawerSessionKind::StackLogs,
                    SessionKind::EnvInspector => DrawerSessionKind::Env,
                    SessionKind::HostShell => DrawerSessionKind::HostShell,
                },
                lines: s.visible_lines().into_iter().map(str::to_string).collect(),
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
            })
            .collect();
        self.active_session_id = self
            .multiplexer
            .active_key()
            .map(SessionKey::slug)
            .or_else(|| self.sessions.first().map(|s| s.id.clone()));
    }

    pub fn apply_host_snapshot(&mut self, snapshot: HostSnapshot) {
        if let Some(host) = self.hosts.iter_mut().find(|h| h.id == snapshot.host_id) {
            host.status = snapshot.status.clone();
            host.runtime = snapshot.runtime;
            host.runtime_version = snapshot.runtime_version.clone();
        }
        self.telemetry = snapshot.telemetry.clone();
        self.container_count = snapshot.containers.len();
        self.active_diagnostic = snapshot.diagnostic.clone();

        let mut grouped: BTreeMap<String, (usize, usize, f64, bool)> = BTreeMap::new();
        let mut alerts = Vec::new();

        for container in &snapshot.containers {
            let group_name = container
                .stack
                .clone()
                .unwrap_or_else(|| "Standalone".to_string());
            let entry = grouped.entry(group_name).or_insert((0, 0, 0.0, true));
            entry.1 += 1;
            entry.2 += container.cpu_percent;
            if matches!(container.state, ContainerState::Running) {
                entry.0 += 1;
            } else {
                entry.3 = false;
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

        let cpu_sample = (self.telemetry.cpu_percent as f32 / 100.0).clamp(0.0, 1.0);
        if self.cpu_history.len() >= 16 {
            self.cpu_history.remove(0);
        }
        self.cpu_history.push(cpu_sample);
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

    pub fn test_ssh_host(&mut self, alias: String, hostname: String, port: u16, user: String) {
        let profile = HostProfile::new(
            HostId::new(format!("ssh:{alias}")),
            alias.clone(),
            RuntimeKind::Docker,
            HostTransport::RemoteSsh {
                alias,
                hostname: hostname.clone(),
                port,
                user: user.clone(),
                identity_file: None,
                proxy_jump: None,
                socket_path: None,
            },
        );
        let Some(engine) = &self.engine else {
            self.status_notice = Some("Engine runtime unavailable".to_string());
            return;
        };
        match engine.test_ssh_connection(&profile) {
            Ok(rtt_ms) => {
                self.status_notice = Some(format!("SSH & Docker socket reachable ({rtt_ms}ms)"));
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
                let diag = diagnose_error(
                    &profile.label,
                    &format!("ssh://{user}@{hostname}:{port}/var/run/docker.sock"),
                    &err.to_string(),
                    None,
                    Some(&user),
                );
                self.active_diagnostic = Some(diag);
                self.active_overlay = ActiveOverlay::EngineError;
            }
        }
    }

    pub fn add_ssh_host(&mut self, alias: String, hostname: String, port: u16, user: String) {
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
        profile.status = HostStatus::Connected { rtt_ms: None };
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
        self.multiplexer.set_active(&shell_key);
        self.sync_sessions_from_multiplexer();
        self.container_count = 6;
        self.pod_count = 2;
        self.anomaly_count = 1;
    }
}
