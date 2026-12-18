use std::collections::BTreeMap;
use std::path::PathBuf;

use podpane_core::model::{
    ContainerState, HostId, HostProfile, HostStatus, HostTransport, RuntimeKind, SshAuthMethod,
    StorageBreakdown,
};
use podpane_core::safety::WriteLockMode;
use podpane_engine::{
    EngineError, HostKeyPromptInfo, HostSnapshot, SshRuntimeCredentials, TopologyMode,
    is_mode_supported,
};
use podpane_platform::ssh::expand_tilde_path;
use zeroize::Zeroizing;

use super::AppState;
use super::types::{
    ActiveOverlay, AppRoute, AttentionItem, StackFolderItem, StackRowItem, StackSourceKind,
};

impl AppState {
    pub fn sync_saved_ssh_hosts_to_settings(&mut self) {
        self.settings.saved_hosts = self
            .hosts
            .iter()
            .filter(|h| h.is_remote_ssh())
            .map(|h| {
                let mut clean = h.clone();
                clean.status = HostStatus::Stopped;
                clean
            })
            .collect();
        self.persist_settings();
    }

    pub fn merge_saved_ssh_hosts_from_settings(&mut self) {
        for saved in &self.settings.saved_hosts {
            if saved.is_remote_ssh() && !self.hosts.iter().any(|h| h.id == saved.id) {
                let mut restored = saved.clone();
                restored.status = HostStatus::Stopped;
                self.hosts.push(restored);
            }
        }
    }
    pub fn active_host(&self) -> Option<&HostProfile> {
        let id = self.active_host_id.as_ref()?;
        self.hosts.iter().find(|h| &h.id == id)
    }

    pub fn select_host(&mut self, id: HostId) {
        let host_changed = self.active_host_id.as_ref() != Some(&id);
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
            self.selected_topology_node = None;
            if host_changed {
                self.selected_stack_folder = None;
                self.selected_stack_file = None;
                self.open_stack_tabs.clear();
                self.compose_new_file_open = false;
                self.compose_busy_message = None;
                self.stack_folders.clear();
            }
            if !is_mode_supported(self.topology_mode, host.runtime) {
                self.topology_mode = TopologyMode::Overview;
            }
            if let Some(cached) = self.host_snapshots.get(&id).cloned() {
                self.apply_snapshot_fields(&cached);
            } else {
                self.rebuild_stack_folders_for_active_host(&BTreeMap::new());
                self.rebuild_topology_cache();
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
        self.sync_saved_ssh_hosts_to_settings();
        self.status_notice = Some(format!("Renamed host to {trimmed}"));
    }

    pub fn mark_host_disconnected(&mut self, host_id: &HostId) {
        if let Some(host) = self.hosts.iter_mut().find(|h| &h.id == host_id) {
            host.status = HostStatus::Stopped;
        }
        self.host_snapshots.remove(host_id);
        if self.active_host_id.as_ref() == Some(host_id) {
            self.clear_active_host_data();
        }
    }

    pub fn set_wsl_distro_stopped(&mut self, distro: &str) {
        let mut ids = Vec::new();
        for host in &mut self.hosts {
            if matches!(
                &host.transport,
                HostTransport::WslDistro { distro_name, .. } if distro_name == distro
            ) {
                host.status = HostStatus::Stopped;
                ids.push(host.id.clone());
            }
        }
        let active_matches = self
            .active_host_id
            .as_ref()
            .is_some_and(|active| ids.contains(active));
        for id in ids {
            self.host_snapshots.remove(&id);
        }
        if active_matches {
            self.clear_active_host_data();
        }
    }

    fn clear_active_host_data(&mut self) {
        self.containers.clear();
        self.images.clear();
        self.volumes.clear();
        self.networks.clear();
        self.pods.clear();
        self.pod_count = 0;
        self.quadlets.clear();
        self.stacks.clear();
        self.attention_items.clear();
        self.anomaly_count = 0;
        self.container_count = 0;
        self.telemetry = Default::default();
        self.storage_breakdown = StorageBreakdown::default();
        self.top_processes.clear();
        self.engine_events.clear();
        self.active_diagnostic = None;
        self.host_loading = false;
        self.loading_message = None;
        let snapshot = self.host_snapshot();
        self.apply_snapshot_fields(&snapshot);
    }

    pub fn remove_host(&mut self, host_id: &HostId) {
        let removed_label = self
            .hosts
            .iter()
            .find(|h| &h.id == host_id)
            .map(|h| h.label.clone());
        self.hosts.retain(|h| &h.id != host_id);
        self.settings
            .recent_stacks
            .retain(|r| &r.host_id != host_id);
        self.stack_workspace_cache
            .retain(|(hid, _), _| hid != host_id);
        self.sync_saved_ssh_hosts_to_settings();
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

        self.rebuild_stack_folders_for_active_host(&discovered_dirs);
        if !is_mode_supported(self.topology_mode, snapshot.runtime) {
            self.topology_mode = TopologyMode::Overview;
        }
        self.rebuild_topology_cache();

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

    /// Rebuilds `stack_folders` strictly scoped to `active_host_id`, merging persisted
    /// recent stacks for that host with Compose directories discovered from its running containers.
    pub fn rebuild_stack_folders_for_active_host(
        &mut self,
        discovered_dirs: &BTreeMap<String, (String, usize, usize)>,
    ) {
        let Some(host_id) = self.active_host_id.clone() else {
            self.stack_folders.clear();
            return;
        };
        let default_source = if self.active_host().is_some_and(HostProfile::is_remote_ssh) {
            StackSourceKind::RemoteSsh
        } else {
            StackSourceKind::LocalFolder
        };

        let existing_in_view = std::mem::take(&mut self.stack_folders);
        let mut next: Vec<StackFolderItem> = Vec::new();

        for recent in self
            .settings
            .recent_stacks
            .iter()
            .filter(|r| r.host_id == host_id)
        {
            if next.iter().any(|f| f.directory == recent.directory) {
                continue;
            }
            let cached = self
                .stack_workspace_cache
                .get(&(host_id.clone(), recent.directory.clone()))
                .cloned()
                .or_else(|| {
                    existing_in_view
                        .iter()
                        .find(|f| f.directory == recent.directory && !f.files.is_empty())
                        .cloned()
                });
            let running = discovered_dirs.iter().any(|(name, (dir, run, _))| {
                *run > 0 && (dir == &recent.directory || name == &recent.name)
            });
            let item = match cached {
                Some(mut item) => {
                    item.running = running;
                    item
                }
                None => StackFolderItem {
                    name: recent.name.clone(),
                    directory: recent.directory.clone(),
                    branch: None,
                    source_kind: if recent.is_git {
                        StackSourceKind::GitRepo
                    } else {
                        default_source
                    },
                    files: Vec::new(),
                    running,
                },
            };
            next.push(item);
        }

        for (stack_name, (work_dir, running, _total)) in discovered_dirs {
            if let Some(existing) = next.iter_mut().find(|f| {
                f.directory == *work_dir || (f.name == *stack_name && f.directory.is_empty())
            }) {
                existing.running = *running > 0;
                if existing.directory.is_empty() {
                    existing.directory = work_dir.clone();
                }
            } else if let Some(mut cached) = self
                .stack_workspace_cache
                .get(&(host_id.clone(), work_dir.clone()))
                .cloned()
            {
                cached.running = *running > 0;
                next.push(cached);
            } else {
                next.push(StackFolderItem {
                    name: stack_name.clone(),
                    directory: work_dir.clone(),
                    branch: None,
                    source_kind: default_source,
                    files: Vec::new(),
                    running: *running > 0,
                });
            }
        }

        if self.engine.is_none() {
            for item in existing_in_view {
                if !next
                    .iter()
                    .any(|f| f.directory == item.directory || f.name == item.name)
                {
                    next.push(item);
                }
            }
        }

        self.stack_folders = next;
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
        self.sync_saved_ssh_hosts_to_settings();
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
        self.sync_saved_ssh_hosts_to_settings();
        self.ssh_testing = false;
        self.ssh_test_feedback = None;
        self.select_host(id);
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

    pub(super) fn current_host_alias_and_runtime(&self) -> (String, RuntimeKind) {
        self.active_host().map_or_else(
            || ("local".to_string(), RuntimeKind::Docker),
            |h| (h.label.clone(), h.runtime),
        )
    }
}
