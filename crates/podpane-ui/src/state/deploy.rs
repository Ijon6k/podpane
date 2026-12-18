use std::path::PathBuf;

use podpane_core::cli_import::parse_run_command;
use podpane_core::model::{ContainerId, ContainerState, ContainerSummary, HostStatus};
use podpane_core::safety::{WriteLockGuard, WriteLockMode};
use podpane_core::settings::RecentStackEntry;
use podpane_engine::{
    ComposeAction, EngineError, FileEditability, HostStackWorkspace, SessionKey, SessionKind,
    StackFileGuardrail, StaticRuntime, StaticSiteSpec, TopologyGraph, TopologyMode,
    build_compose_command, build_git_clone_command, build_git_pull_rebuild_command,
    build_topology_graph, calculate_dry_run_prune, check_stack_file_editable,
    generate_static_dockerfile, load_local_stack_workspace,
};

use super::AppState;
use super::types::{
    ActiveOverlay, AppRoute, DeploySubTab, HostSecretItem, StackFileItem, StackFolderItem,
    StackSourceKind,
};

impl AppState {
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
        let has_branch = ws.branch.is_some();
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
            self.stack_folders[existing_idx] = item.clone();
        } else {
            self.stack_folders.insert(0, item.clone());
        }
        if let Some(host_id) = self.active_host_id.clone()
            && !ws.directory.is_empty()
        {
            self.stack_workspace_cache
                .insert((host_id, ws.directory.clone()), item);
            let is_git = source_kind == StackSourceKind::GitRepo || has_branch;
            self.record_recent_stack(&folder_name, &ws.directory, is_git);
        }
        self.selected_stack_folder = Some(folder_name);
        self.open_stack_tabs = open_tabs;
        self.selected_stack_file = primary_file;
        self.compose_new_file_open = false;
        self.compose_busy_message = None;
    }

    /// Upserts a recent stack entry for the active host in persisted `settings.json` (max 20/host).
    pub fn record_recent_stack(&mut self, name: &str, directory: &str, is_git: bool) {
        let Some(host_id) = self.active_host_id.clone() else {
            return;
        };
        let clean_dir = directory.trim();
        if clean_dir.is_empty() {
            return;
        }
        self.settings
            .recent_stacks
            .retain(|r| !(r.host_id == host_id && r.directory == clean_dir));
        self.settings.recent_stacks.insert(
            0,
            RecentStackEntry {
                host_id: host_id.clone(),
                name: name.to_string(),
                directory: clean_dir.to_string(),
                is_git,
            },
        );
        let mut seen_for_host = 0_usize;
        self.settings.recent_stacks.retain(|r| {
            if r.host_id == host_id {
                seen_for_host += 1;
                seen_for_host <= 20
            } else {
                true
            }
        });
        self.persist_settings();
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
                {
                    if let Some(file) = folder.files.iter_mut().find(|f| &f.path == file_path) {
                        file.size_bytes = content.len();
                        file.content = content;
                        file.modified = false;
                        self.status_notice = Some(format!("Saved {file_path}"));
                    }
                    if let Some(host_id) = self.active_host_id.clone()
                        && !folder.directory.is_empty()
                    {
                        self.stack_workspace_cache
                            .insert((host_id, folder.directory.clone()), folder.clone());
                    }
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

    pub fn rebuild_topology_cache(&mut self) {
        self.cached_topology = Some(build_topology_graph(
            self.topology_mode,
            &self.host_snapshot(),
        ));
    }

    pub fn set_topology_mode(&mut self, mode: TopologyMode) {
        if self.topology_mode != mode {
            self.topology_mode = mode;
            self.selected_topology_node = None;
            self.topology_pan_x = 0.0;
            self.topology_pan_y = 0.0;
            self.rebuild_topology_cache();
        }
    }

    pub fn topology_graph(&self) -> TopologyGraph {
        if let Some(cached) = &self.cached_topology
            && cached.mode == self.topology_mode
        {
            return cached.clone();
        }
        build_topology_graph(self.topology_mode, &self.host_snapshot())
    }

    pub fn adjust_topology_zoom(&mut self, delta: f32) {
        self.topology_zoom = (self.topology_zoom + delta).clamp(0.5, 2.0);
    }
}
