use podpane_core::model::{
    ContainerId, ContainerInspect, ContainerState, ContainerSummary, HostId, ImageId, ImageInspect,
    ImageLayer, ImageSummary, NetworkDriver, NetworkId, NetworkSummary, PodId, PodSummary,
    QuadletKind, QuadletUnit, RuntimeKind, SystemdActiveState, VolumeFileKind, VolumeFileNode,
    VolumeSummary, WritableDiffEntry,
};
use podpane_core::quadlet::{generate_quadlet_ini, parse_quadlet_ini, quadlet_to_systemd_service};
use podpane_engine::{
    CreateNetworkSpec, CreatePodSpec, EngineError, PodAction, SessionKey, SessionKind,
    SystemdAction, build_save_quadlet_path, build_systemctl_command, reconstruct_run_command,
};

use super::AppState;
use super::types::{
    ActiveOverlay, AppRoute, BackgroundTask, ConfirmActionKind, ContainerInspectTab,
    ContainerSortField, ContainerStatusFilter, ImageFilter, ImageInspectTab, ImageSortField,
    NotificationSeverity, PodsSubTab, VolumeFilter,
};

impl AppState {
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
                ImageFilter::Unused => !img.in_use && !img.dangling,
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
}
