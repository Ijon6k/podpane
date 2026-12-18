pub mod deploy;
pub mod hosts;
pub mod notifications;
pub mod sessions;
pub mod types;
pub mod workloads;

pub use types::*;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::Arc;

use podpane_core::diagnostics::{CrashReport, SystemInfoSnapshot};
use podpane_core::model::{
    ContainerId, ContainerInspect, ContainerSummary, DiagnosticError, EngineEvent, HostId,
    HostProfile, HostTelemetry, ImageInspect, ImageLayer, ImageSummary, LingerStatus, NetworkId,
    NetworkSummary, PodSummary, ProcessEntry, PruneDryRunPlan, QuadletUnit, SshAuthMethod,
    StorageBreakdown, SystemdScope, VolumeFileNode, VolumeSummary, WritableDiffEntry,
};
use podpane_core::quadlet::QuadletSpec;
use podpane_core::safety::WriteLockMode;
use podpane_core::settings::{
    AppSettings, RegistryConfig, ReleaseChannel, load_settings_or_default, save_settings_atomic,
};
use podpane_core::theme::PodpaneTheme;
use podpane_engine::{
    EngineError, EngineManager, HostDirectoryListing, HostKeyPromptInfo, HostSnapshot,
    PruneFilterOptions, SessionMultiplexer, StaticRuntime, StaticSiteSpec, TerminalScreenSnapshot,
    TopologyGraph, TopologyMode, UpdateCheckOutcome, generate_static_dockerfile,
};
use podpane_platform::AppPaths;
use podpane_platform::discovery::discover_local_hosts;
use podpane_platform::keyring::{CredentialStore, NativeKeyringStore, registry_token_account};

use podpane_platform::ssh::{SshHostEntry, default_ssh_config_path, parse_ssh_config_file};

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
    pub editing_host_id: Option<HostId>,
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
    pub pending_container_ops: HashMap<ContainerId, PendingContainerOp>,
    pub toasts: Vec<ToastItem>,
    pub ssh_password_prompt_host_id: Option<HostId>,
    pub ssh_password_prompt_remember: bool,
    pub inspected_container: Option<ContainerInspect>,
    pub inspected_container_tab: ContainerInspectTab,
    pub inspected_container_diff: Vec<WritableDiffEntry>,
    pub diff_search: String,
    pub port_popover_container: Option<ContainerId>,
    pub active_ssh_tunnels: BTreeMap<String, podpane_engine::ActiveTunnelInfo>,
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
    pub stack_workspace_cache: HashMap<(HostId, String), StackFolderItem>,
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
    pub cached_topology: Option<TopologyGraph>,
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
            editing_host_id: None,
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
            pending_container_ops: HashMap::new(),
            toasts: Vec::new(),
            ssh_password_prompt_host_id: None,
            ssh_password_prompt_remember: false,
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
            stack_workspace_cache: HashMap::new(),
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
            topology_mode: TopologyMode::Overview,
            cached_topology: None,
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
        self.editing_host_id = None;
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

    pub fn load_persisted_settings(&mut self, paths: &AppPaths) {
        let settings_path = paths.settings_file_path();
        let loaded = load_settings_or_default(&settings_path);
        self.settings = loaded;
        self.settings_path = Some(settings_path);
        self.app_paths = Some(paths.clone());
        self.merge_saved_ssh_hosts_from_settings();
        self.rebuild_stack_folders_for_active_host(&BTreeMap::new());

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
        use podpane_core::cli_import::parse_run_command;
        use podpane_core::model::{
            ContainerState, DiskUsageCategory, EventSeverity, HostStatus, HostTransport, ImageId,
            IpamConfig, NetworkDriver, PodId, PortBinding, QuadletKind, RuntimeKind,
            SystemdActiveState,
        };
        use podpane_engine::{SessionKey, SessionKind};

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
        self.rebuild_topology_cache();
    }
}
