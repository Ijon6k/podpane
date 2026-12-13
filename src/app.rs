//! Application shell: state, navigation, async engine I/O, appearance, and
//! the layout. Dashboard values are sampled live; nothing here is hardcoded.

use std::time::Duration;

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::select::{SelectEvent, SelectState};
use gpui_kit::component::IndexPath;
use gpui_kit::prelude::*;
use gpui_kit::Hsla;
use gpui_kit::*;

use crate::backend;
use crate::models::demo;
use crate::models::system::*;
use crate::settings::Appearance;
use crate::theme;
use crate::ui::{header, pages, sidebar};

#[derive(Clone)]
pub struct Console {
    pub title: SharedString,
    pub container: SharedString,
    pub terminal: bool,
    pub output: String,
    pub loading: bool,
}

#[derive(Clone)]
struct Target {
    workspace: Workspace,
    engine: EngineKind,
}

#[derive(Clone, Copy)]
enum ContainerOp {
    Start,
    Stop,
    Restart,
    Remove,
}

impl ContainerOp {
    fn verb(self) -> &'static str {
        match self {
            ContainerOp::Start => "Starting",
            ContainerOp::Stop => "Stopping",
            ContainerOp::Restart => "Restarting",
            ContainerOp::Remove => "Removing",
        }
    }

    fn past(self) -> &'static str {
        match self {
            ContainerOp::Start => "Started",
            ContainerOp::Stop => "Stopped",
            ContainerOp::Restart => "Restarted",
            ContainerOp::Remove => "Removed",
        }
    }

    fn run(self, workspace: &Workspace, engine: EngineKind, name: &str) -> Result<String, String> {
        match self {
            ContainerOp::Start => backend::start(workspace, engine, name),
            ContainerOp::Stop => backend::stop(workspace, engine, name),
            ContainerOp::Restart => backend::restart(workspace, engine, name),
            ContainerOp::Remove => backend::remove(workspace, engine, name),
        }
    }
}

pub struct ContainO {
    // Navigation
    pub route: Route,
    pub view_mode: ContainerViewMode,
    pub filter: ContainerFilter,
    pub expanded: Option<usize>,

    // Real data
    pub containers: Vec<Container>,
    pub console: Option<Console>,
    pub images: Vec<ImageInfo>,
    pub image_filter: ImageFilter,
    pub images_loading: bool,
    pub images_total: usize,
    pub images_unused: usize,
    pub volumes_total: usize,
    pub pods_total: usize,

    // Live dashboard data
    pub metrics: SystemMetrics,
    pub storage: StorageBreakdown,
    pub prune_items: Vec<PruneItem>,
    pub prune_selected: Vec<bool>,

    // Appearance
    pub appearance: Appearance,

    // Workspace & engine
    pub workspaces: Vec<Workspace>,
    pub active_workspace: usize,
    pub engine: EngineKind,
    pub env_select: Entity<SelectState<Vec<SharedString>>>,

    // Deploy form
    pub deploy_tab: DeployTab,
    pub deploy_mode: DeployMode,
    pub search: Entity<InputState>,
    pub image_search: Entity<InputState>,
    pub pull_input: Entity<InputState>,
    pub name_input: Entity<InputState>,
    pub image_input: Entity<InputState>,
    pub command_input: Entity<InputState>,
    pub workdir_input: Entity<InputState>,
    pub user_input: Entity<InputState>,
    pub pod_input: Entity<InputState>,
    pub userns_input: Entity<InputState>,
    pub labels_input: Entity<InputState>,
    pub cpu_limit_input: Entity<InputState>,
    pub cpu_shares_input: Entity<InputState>,
    pub mem_limit_input: Entity<InputState>,
    pub swap_limit_input: Entity<InputState>,
    pub env_rows: Vec<(Entity<InputState>, Entity<InputState>)>,
    pub restart_policy: RestartPolicy,
    pub quadlet_switch: bool,
    pub autoupdate_switch: bool,
    pub readonly_switch: bool,
    pub privileged_switch: bool,

    // Terminal exec input
    pub exec_input: Entity<InputState>,

    // Status & background tasks
    pub status: SharedString,
    pub _subscriptions: Vec<Subscription>,
    _tasks: Vec<Task<()>>,
}

impl ContainO {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let appearance = Appearance::load();
        theme::apply(cx, window, &appearance);

        let workspaces = backend::detect_workspaces();
        let labels: Vec<SharedString> = workspaces.iter().map(|w| w.label.clone()).collect();

        let env_select = cx.new(|cx| SelectState::new(labels, Some(IndexPath::new(0)), window, cx));

        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search..."));
        let image_search = cx.new(|cx| InputState::new(window, cx).placeholder("Filter images…"));
        let pull_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("docker.io/library/nginx:alpine"));
        let exec_input = cx.new(|cx| InputState::new(window, cx).placeholder("ls -la /etc"));
        let name_input = input(window, cx, "Container name", "web-proxy");
        let image_input = input(window, cx, "Image", "docker.io/library/nginx:alpine");
        let command_input = input(window, cx, "Command override", "");
        let workdir_input = input(window, cx, "Working dir", "/usr/share/nginx/html");
        let user_input = input(window, cx, "User", "1000:1000");
        let pod_input = input(window, cx, "Attach to Pod", "");
        let userns_input = input(window, cx, "User namespace", "keep-id");
        let labels_input = input(window, cx, "Labels", "app=web-proxy,tier=edge");
        let cpu_limit_input = input(window, cx, "CPU limit", "1.0");
        let cpu_shares_input = input(window, cx, "CPU shares", "512");
        let mem_limit_input = input(window, cx, "Memory limit", "512m");
        let swap_limit_input = input(window, cx, "Swap limit", "1g");

        let mut env_rows = Vec::new();
        for (key, value) in demo::env_rows() {
            env_rows.push((
                cx.new(|cx| {
                    InputState::new(window, cx)
                        .placeholder("KEY")
                        .default_value(key)
                }),
                cx.new(|cx| {
                    InputState::new(window, cx)
                        .placeholder("value")
                        .default_value(value)
                }),
            ));
        }

        let mut prune_selected = vec![false; PruneKind::ALL.len()];
        for ix in [0usize, 1, 4] {
            if let Some(flag) = prune_selected.get_mut(ix) {
                *flag = true;
            }
        }

        let mut this = Self {
            route: Route::Containers,
            view_mode: ContainerViewMode::List,
            filter: ContainerFilter::All,
            expanded: None,

            containers: Vec::new(),
            console: None,
            images: Vec::new(),
            image_filter: ImageFilter::All,
            images_loading: false,
            images_total: 0,
            images_unused: 0,
            volumes_total: 0,
            pods_total: 0,

            metrics: SystemMetrics::default(),
            storage: StorageBreakdown::default(),
            prune_items: default_prune_items(),
            prune_selected,

            appearance,

            workspaces,
            active_workspace: 0,
            engine: EngineKind::Podman,
            env_select,

            deploy_tab: DeployTab::Single,
            deploy_mode: DeployMode::Guided,
            search,
            image_search,
            pull_input,
            name_input,
            image_input,
            command_input,
            workdir_input,
            user_input,
            pod_input,
            userns_input,
            labels_input,
            cpu_limit_input,
            cpu_shares_input,
            mem_limit_input,
            swap_limit_input,
            env_rows,
            restart_policy: RestartPolicy::UnlessStopped,
            quadlet_switch: true,
            autoupdate_switch: false,
            readonly_switch: false,
            privileged_switch: false,

            exec_input,

            status: "Detecting container engines…".into(),
            _subscriptions: Vec::new(),
            _tasks: Vec::new(),
        };

        let sub = cx.subscribe_in(
            &this.env_select,
            window,
            |this, _state, event: &SelectEvent<Vec<SharedString>>, _window, cx| {
                if let SelectEvent::Confirm(Some(label)) = event {
                    if let Some(ix) = this
                        .workspaces
                        .iter()
                        .position(|w| w.label.as_ref() == label.as_ref())
                    {
                        this.active_workspace = ix;
                        this.console = None;
                        this.expanded = None;
                        this.images.clear();
                        let workspace = this.workspaces[ix].clone();
                        if let Some(engine) = backend::choose_engine(&workspace, this.engine) {
                            this.engine = engine;
                        }
                        this.status = format!(
                            "Switched to {} · {}",
                            workspace.label.as_ref(),
                            this.engine.label()
                        )
                        .into();
                        this.reload_containers(cx);
                        if this.route == Route::Images {
                            this.load_images(cx);
                        }
                    }
                }
            },
        );
        this._subscriptions.push(sub);

        let sub = cx.subscribe_in(
            &this.image_search,
            window,
            |_this, _state, event: &InputEvent, _window, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            },
        );
        this._subscriptions.push(sub);

        // Probe engines for every workspace, then list the active one.
        let snapshot = this.workspaces.clone();
        let task = cx.spawn(async move |weak, cx| {
            let detected = cx
                .background_executor()
                .spawn(async move { backend::bootstrap(snapshot) })
                .await;
            let _ = weak.update(cx, |this, cx| {
                this.apply_bootstrap(detected, cx);
                cx.notify();
            });
        });
        this._tasks.push(task);

        // Live sampler: host CPU/RAM every 3s, engine stats every 6s, storage
        // and prune every 30s. Histories are capped; nothing grows unbounded.
        let task = cx.spawn(async move |weak, cx| {
            let mut sampler = backend::Sampler::new();
            let mut tick: u64 = 0;

            loop {
                let target = match weak.update(cx, |this, _| this.current_target()) {
                    Ok(target) => target,
                    Err(_) => break,
                };

                let Some(target) = target else {
                    // Engines are still being probed; retry shortly instead of
                    // stopping the sampler forever.
                    cx.background_executor().timer(Duration::from_secs(2)).await;
                    continue;
                };

                let include_storage = tick % 10 == 0;
                let include_engine = tick % 2 == 0;
                tick = tick.wrapping_add(1);

                let job = cx
                    .background_executor()
                    .spawn(async move {
                        let sample = sampler.collect(
                            &target.workspace,
                            target.engine,
                            include_storage,
                            include_engine,
                        );
                        (sampler, sample)
                    })
                    .await;

                sampler = job.0;
                let sample = job.1;

                if weak
                    .update(cx, |this, cx| {
                        this.apply_sample(sample);
                        cx.notify();
                    })
                    .is_err()
                {
                    break;
                }

                cx.background_executor().timer(Duration::from_secs(3)).await;
            }
        });
        this._tasks.push(task);

        this
    }

    // -----------------------------------------------------------------
    // Derived state
    // -----------------------------------------------------------------

    pub fn engine_version(&self) -> Option<&str> {
        self.workspaces
            .get(self.active_workspace)
            .and_then(|workspace| workspace.version(self.engine))
    }

    pub fn engine_status(&self) -> SharedString {
        match self.engine_version() {
            Some(version) => format!("{} {}", self.engine.label(), version).into(),
            None => "no engine detected".into(),
        }
    }

    pub fn workspace_label(&self) -> SharedString {
        self.workspaces
            .get(self.active_workspace)
            .map(|workspace| workspace.label.clone())
            .unwrap_or_else(|| "Local host".into())
    }

    pub fn engine_available(&self) -> bool {
        self.engine_version().is_some()
    }

    pub fn running_count(&self) -> usize {
        self.containers.iter().filter(|c| c.is_running()).count()
    }

    pub fn stopped_count(&self) -> usize {
        self.containers.len().saturating_sub(self.running_count())
    }

    pub fn selected_prune_count(&self) -> usize {
        self.prune_selected.iter().filter(|v| **v).count()
    }

    pub fn selected_prune_bytes(&self) -> u64 {
        self.prune_items
            .iter()
            .zip(self.prune_selected.iter())
            .filter(|(_, selected)| **selected)
            .map(|(item, _)| item.size_bytes)
            .sum()
    }

    pub fn visible_containers(&self) -> Vec<(usize, &Container)> {
        self.containers
            .iter()
            .enumerate()
            .filter(|(_, c)| match self.filter {
                ContainerFilter::All => true,
                ContainerFilter::Running => c.is_running(),
                ContainerFilter::Stopped => !c.is_running(),
            })
            .collect()
    }

    pub fn canvas_bg(&self) -> Hsla {
        theme::c_alpha(
            self.appearance.palette().canvas,
            self.appearance.canvas_alpha(),
        )
    }

    pub fn sidebar_bg(&self) -> Hsla {
        theme::c_alpha(
            self.appearance.palette().sidebar,
            self.appearance.sidebar_alpha(),
        )
    }

    fn current_target(&self) -> Option<Target> {
        let workspace = self.workspaces.get(self.active_workspace)?.clone();
        workspace.version(self.engine)?;
        Some(Target {
            workspace,
            engine: self.engine,
        })
    }

    // -----------------------------------------------------------------
    // Actions
    // -----------------------------------------------------------------

    pub fn navigate(&mut self, route: Route, cx: &mut Context<Self>) {
        if self.route != route {
            self.route = route;
            if route != Route::Containers {
                self.expanded = None;
                self.console = None;
            }
            cx.notify();
        }

        if route == Route::Images {
            self.load_images(cx);
        }
    }

    pub fn switch_engine(&mut self, cx: &mut Context<Self>) {
        let Some(workspace) = self.workspaces.get(self.active_workspace).cloned() else {
            return;
        };
        let next = self.engine.toggled();

        if workspace.version(next).is_none() {
            self.status = format!(
                "{} is not installed in {}",
                next.label(),
                workspace.label.as_ref()
            )
            .into();
            cx.notify();
            return;
        }

        self.engine = next;
        self.console = None;
        self.images.clear();
        self.status = format!(
            "Switched engine · {} {}",
            next.label(),
            workspace.version(next).unwrap_or("?")
        )
        .into();
        self.reload_containers(cx);
        if self.route == Route::Images {
            self.load_images(cx);
        }
    }

    pub fn refresh_containers(&mut self, cx: &mut Context<Self>) {
        self.reload_containers(cx);
        self.refresh_storage(cx);
    }

    pub fn load_images(&mut self, cx: &mut Context<Self>) {
        let Some(target) = self.current_target() else {
            self.images.clear();
            self.images_loading = false;
            self.status = "No engine available for images".into();
            cx.notify();
            return;
        };

        self.images_loading = true;
        self.status = "Loading images…".into();
        cx.notify();

        let task = cx.spawn(async move |weak, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { backend::list_images(&target.workspace, target.engine) })
                .await;

            let _ = weak.update(cx, |this, cx| {
                this.images_loading = false;
                match result {
                    Ok(images) => {
                        this.images_total = images.len();
                        let count = images.len();
                        this.images = images;
                        this.status = format!("{} images · {}", count, this.engine.label()).into();
                    }
                    Err(err) => {
                        this.images.clear();
                        this.status = format!("Images error: {}", truncate(&err, 260)).into();
                    }
                }
                cx.notify();
            });
        });
        self._tasks.push(task);
    }

    pub fn pull_image(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let reference = self.pull_input.read(cx).value().trim().to_string();
        if reference.is_empty() {
            self.status = "Enter an image reference to pull".into();
            cx.notify();
            return;
        }

        let Some(target) = self.current_target() else {
            self.status = "No engine available to pull".into();
            cx.notify();
            return;
        };

        self.pull_input
            .update(cx, |state, cx| state.set_value("", window, cx));
        self.status = format!("Pulling {reference}…").into();
        cx.notify();

        let bg_reference = reference.clone();
        let ui_reference = reference;
        let task = cx.spawn(async move |weak, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    backend::pull_image(&target.workspace, target.engine, &bg_reference)
                })
                .await;

            let _ = weak.update(cx, |this, cx| {
                match result {
                    Ok(_) => {
                        this.status = format!("Pulled {}", ui_reference).into();
                        this.load_images(cx);
                        this.refresh_storage(cx);
                    }
                    Err(err) => {
                        this.status = format!("Pull failed: {}", truncate(&err, 260)).into();
                    }
                }
                cx.notify();
            });
        });
        self._tasks.push(task);
    }

    pub fn delete_image(&mut self, id: String, label: String, cx: &mut Context<Self>) {
        let Some(target) = self.current_target() else {
            self.status = "No engine available to remove images".into();
            cx.notify();
            return;
        };

        self.status = format!("Removing {label}…").into();
        cx.notify();

        let task = cx.spawn(async move |weak, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { backend::remove_image(&target.workspace, target.engine, &id) })
                .await;

            let _ = weak.update(cx, |this, cx| {
                match result {
                    Ok(_) => {
                        this.status = format!("Removed {label}").into();
                        this.load_images(cx);
                        this.refresh_storage(cx);
                    }
                    Err(err) => {
                        this.status = format!("Remove failed: {}", truncate(&err, 260)).into();
                    }
                }
                cx.notify();
            });
        });
        self._tasks.push(task);
    }

    pub fn filtered_images(&self, cx: &App) -> Vec<ImageInfo> {
        let query = self.image_search.read(cx).value().to_lowercase();
        self.images
            .iter()
            .filter(|image| match self.image_filter {
                ImageFilter::All => true,
                ImageFilter::Dangling => image.dangling,
            })
            .filter(|image| {
                query.is_empty()
                    || image.reference.to_lowercase().contains(&query)
                    || image.id.to_lowercase().contains(&query)
            })
            .cloned()
            .collect()
    }

    pub fn dangling_image_count(&self) -> usize {
        self.images.iter().filter(|image| image.dangling).count()
    }

    pub fn toggle_expanded(&mut self, index: usize, cx: &mut Context<Self>) {
        self.expanded = if self.expanded == Some(index) {
            None
        } else {
            Some(index)
        };
        cx.notify();
    }

    pub fn set_appearance(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        edit: impl FnOnce(&mut Appearance),
    ) {
        edit(&mut self.appearance);
        self.appearance.save();
        theme::apply(cx, window, &self.appearance);
        cx.notify();
    }

    pub fn reset_appearance(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.appearance = Appearance::default();
        self.appearance.save();
        theme::apply(cx, window, &self.appearance);
        cx.notify();
    }

    fn apply_bootstrap(&mut self, workspaces: Vec<Workspace>, cx: &mut Context<Self>) {
        let active_label = self.workspace_label();
        self.workspaces = workspaces;

        if let Some(ix) = self.workspaces.iter().position(|w| w.label == active_label) {
            self.active_workspace = ix;
        }
        if self.active_workspace >= self.workspaces.len() {
            self.active_workspace = 0;
        }

        if let Some(workspace) = self.workspaces.get(self.active_workspace) {
            if let Some(engine) = backend::choose_engine(workspace, self.engine) {
                self.engine = engine;
            }
        }

        self.reload_containers(cx);
    }

    pub fn reload_containers(&mut self, cx: &mut Context<Self>) {
        let Some(workspace) = self.workspaces.get(self.active_workspace).cloned() else {
            return;
        };
        let engine = self.engine;

        if workspace.version(engine).is_none() {
            self.containers.clear();
            self.metrics.workloads_running = 0;
            self.metrics.workloads_total = 0;
            self.status = format!(
                "No {} detected in {}",
                engine.label(),
                workspace.label.as_ref()
            )
            .into();
            cx.notify();
            return;
        }

        let label = workspace.label.clone();
        self.status = format!(
            "Loading containers · {} · {}…",
            label.as_ref(),
            engine.label()
        )
        .into();
        cx.notify();

        let task = cx.spawn(async move |weak, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { backend::list_containers(&workspace, engine) })
                .await;

            let _ = weak.update(cx, |this, cx| {
                match result {
                    Ok(containers) => {
                        this.metrics.workloads_running =
                            containers.iter().filter(|c| c.is_running()).count();
                        this.metrics.workloads_total = containers.len();
                        this.containers = containers;
                        let version = this.engine_version().unwrap_or("?").to_string();
                        this.status = format!(
                            "Connected · {} · {} {} · {} containers",
                            label.as_ref(),
                            this.engine.label(),
                            version,
                            this.containers.len()
                        )
                        .into();
                    }
                    Err(err) => {
                        this.containers.clear();
                        this.metrics.workloads_running = 0;
                        this.metrics.workloads_total = 0;
                        this.status =
                            format!("Engine error · {}: {}", label.as_ref(), truncate(&err, 260))
                                .into();
                    }
                }
                cx.notify();
            });
        });
        self._tasks.push(task);
    }

    fn refresh_storage(&mut self, cx: &mut Context<Self>) {
        let Some(target) = self.current_target() else {
            return;
        };
        let task = cx.spawn(async move |weak, cx| {
            let report = cx
                .background_executor()
                .spawn(async move { backend::storage_report(&target.workspace, target.engine) })
                .await;

            let _ = weak.update(cx, |this, cx| {
                if let Ok(report) = report {
                    this.apply_storage_report(&report);
                }
                cx.notify();
            });
        });
        self._tasks.push(task);
    }

    fn apply_sample(&mut self, sample: backend::Sample) {
        let host = sample.host;
        let cores = host.cores.max(1) as u32;

        self.metrics.cores = cores;
        self.metrics.cpu_percent = host.cpu_percent;
        self.metrics.cpu_per_core = host.cpu_percent / cores as f32;
        push_history(&mut self.metrics.cpu_history, host.cpu_percent);

        let total_gb = host.mem_total as f32 / 1e9;
        let used_gb = host.mem_used as f32 / 1e9;

        if let Some(engine) = sample.engine {
            self.metrics.mem_engine_gb = engine.mem_used as f32 / 1e9;
        }

        let sys_gb = (used_gb - self.metrics.mem_engine_gb).max(0.0);
        self.metrics.mem_total_gb = total_gb;
        self.metrics.mem_host_gb = sys_gb;
        self.metrics.mem_free_gb = (total_gb - used_gb).max(0.0);
        push_history(&mut self.metrics.mem_host_history, sys_gb);
        push_history(
            &mut self.metrics.mem_engine_history,
            self.metrics.mem_engine_gb,
        );

        if host.disk_total > 0 {
            self.metrics.disk_total_gb = host.disk_total as f32 / 1e9;
            self.metrics.disk_free_gb = host.disk_available as f32 / 1e9;
        }

        if let Some(storage) = sample.storage {
            self.apply_storage_report(&storage);
        }

        self.metrics.workloads_running = self.running_count();
        self.metrics.workloads_total = self.containers.len();
        self.metrics.workloads_uptime = "Live sample";
    }

    fn apply_storage_report(&mut self, report: &backend::StorageReport) {
        let engine_gb = report.engine_total() as f32 / 1e9;
        let total_gb = self.metrics.disk_total_gb;
        let free_gb = self.metrics.disk_free_gb;
        let host_gb = (total_gb - free_gb - engine_gb).max(0.0);

        self.metrics.disk_engine_gb = engine_gb;
        self.metrics.disk_host_gb = host_gb;

        self.storage = StorageBreakdown {
            host_gb,
            images_gb: report.images_size as f32 / 1e9,
            volumes_gb: report.volumes_size as f32 / 1e9,
            containers_gb: report.containers_size as f32 / 1e9,
            cache_gb: report.cache_size as f32 / 1e9,
            free_gb,
        };

        self.images_total = report.images_total;
        self.images_unused = report.images_total.saturating_sub(report.images_active);
        self.volumes_total = report.volumes_total;
        self.pods_total = report.pods_total;

        update_prune_items(&mut self.prune_items, report);
    }

    pub fn prune_selected(&mut self, cx: &mut Context<Self>) {
        let kinds: Vec<PruneKind> = self
            .prune_items
            .iter()
            .zip(self.prune_selected.iter())
            .filter(|(_, selected)| **selected)
            .map(|(item, _)| item.kind)
            .collect();

        if kinds.is_empty() {
            self.status = "Select at least one artifact to prune".into();
            cx.notify();
            return;
        }

        let Some(target) = self.current_target() else {
            self.status = "No engine available for prune".into();
            cx.notify();
            return;
        };

        let count = kinds.len();
        self.status = format!("Pruning {count} artifacts…").into();
        cx.notify();

        let task = cx.spawn(async move |weak, cx| {
            let errors = cx
                .background_executor()
                .spawn(async move {
                    let mut errors = Vec::new();
                    for kind in kinds {
                        if let Err(err) = backend::prune(&target.workspace, target.engine, kind) {
                            errors.push(format!("{}: {}", kind.name(), truncate(&err, 120)));
                        }
                    }
                    errors
                })
                .await;

            let _ = weak.update(cx, |this, cx| {
                this.status = if errors.is_empty() {
                    format!("Pruned {count} artifacts")
                } else {
                    format!(
                        "Prune finished with {} error(s): {}",
                        errors.len(),
                        errors.join(" · ")
                    )
                }
                .into();
                this.reload_containers(cx);
                this.refresh_storage(cx);
                cx.notify();
            });
        });
        self._tasks.push(task);
    }

    fn container_op(&mut self, index: usize, op: ContainerOp, cx: &mut Context<Self>) {
        let Some(container) = self.containers.get(index) else {
            return;
        };
        let name = container.name.to_string();
        let Some(workspace) = self.workspaces.get(self.active_workspace).cloned() else {
            return;
        };
        if workspace.version(self.engine).is_none() {
            self.status = "No engine available for this workspace".into();
            cx.notify();
            return;
        }
        let engine = self.engine;

        self.status = format!("{} {}…", op.verb(), name).into();
        cx.notify();

        let bg_name = name.clone();
        let ui_name = name.clone();
        let task = cx.spawn(async move |weak, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { op.run(&workspace, engine, &bg_name) })
                .await;

            let _ = weak.update(cx, |this, cx| {
                match result {
                    Ok(_) => {
                        if matches!(op, ContainerOp::Remove) {
                            this.console = None;
                        }
                        this.status =
                            format!("{} {} · {}", op.past(), ui_name, this.engine.label()).into();
                    }
                    Err(err) => {
                        this.status =
                            format!("{} {} failed: {}", op.verb(), ui_name, truncate(&err, 240))
                                .into();
                    }
                }
                this.reload_containers(cx);
                cx.notify();
            });
        });
        self._tasks.push(task);
    }

    pub fn set_container_running(&mut self, index: usize, running: bool, cx: &mut Context<Self>) {
        let op = if running {
            ContainerOp::Start
        } else {
            ContainerOp::Stop
        };
        self.container_op(index, op, cx);
    }

    pub fn restart_container(&mut self, index: usize, cx: &mut Context<Self>) {
        self.container_op(index, ContainerOp::Restart, cx);
    }

    pub fn delete_container(&mut self, index: usize, cx: &mut Context<Self>) {
        self.container_op(index, ContainerOp::Remove, cx);
    }

    // -----------------------------------------------------------------
    // Logs / terminal console
    // -----------------------------------------------------------------

    pub fn open_logs(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(container) = self.containers.get(index) else {
            return;
        };
        let Some(workspace) = self.workspaces.get(self.active_workspace).cloned() else {
            return;
        };
        if workspace.version(self.engine).is_none() {
            self.status = "No engine available for logs".into();
            cx.notify();
            return;
        }
        let engine = self.engine;
        let name = container.name.clone();

        self.console = Some(Console {
            title: format!("Logs · {}", name.as_ref()).into(),
            container: name.clone(),
            terminal: false,
            output: String::new(),
            loading: true,
        });
        self.status = format!("Fetching logs for {}…", name.as_ref()).into();
        cx.notify();

        self.spawn_logs(name, workspace, engine, cx);
    }

    fn spawn_logs(
        &mut self,
        name: SharedString,
        workspace: Workspace,
        engine: EngineKind,
        cx: &mut Context<Self>,
    ) {
        let bg_name = name.to_string();
        let ui_name = name;
        let task = cx.spawn(async move |weak, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { backend::logs(&workspace, engine, &bg_name, 300) })
                .await;

            let _ = weak.update(cx, |this, cx| {
                if let Some(console) = this.console.as_mut() {
                    if !console.terminal && console.container == ui_name {
                        console.loading = false;
                        let mut text = match result {
                            Ok(out) if out.trim().is_empty() => "(no log output)".to_string(),
                            Ok(out) => out,
                            Err(err) => format!("error: {}", truncate(&err, 2000)),
                        };
                        cap_console(&mut text);
                        console.output = text;
                    }
                }
                cx.notify();
            });
        });
        self._tasks.push(task);
    }

    pub fn refresh_console(&mut self, cx: &mut Context<Self>) {
        let Some(console) = self.console.as_ref() else {
            return;
        };
        if console.terminal {
            return;
        }
        let name = console.container.clone();
        let Some(workspace) = self.workspaces.get(self.active_workspace).cloned() else {
            return;
        };
        if workspace.version(self.engine).is_none() {
            return;
        }
        let engine = self.engine;

        if let Some(console) = self.console.as_mut() {
            console.loading = true;
            console.output.clear();
        }
        self.status = format!("Refreshing logs for {}…", name.as_ref()).into();
        cx.notify();

        self.spawn_logs(name, workspace, engine, cx);
    }

    pub fn open_terminal(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(container) = self.containers.get(index) else {
            return;
        };
        let name = container.name.clone();

        self.console = Some(Console {
            title: format!("Terminal · {}", name.as_ref()).into(),
            container: name.clone(),
            terminal: true,
            output: format!(
                "Attached to {} (non-interactive exec).\nType a command and press Run. Example: ls -la /etc\n",
                name.as_ref()
            ),
            loading: false,
        });
        self.status = format!("Terminal ready · {}", name.as_ref()).into();
        cx.notify();
    }

    pub fn close_console(&mut self, cx: &mut Context<Self>) {
        self.console = None;
        cx.notify();
    }

    pub fn run_exec(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(console) = self.console.as_ref() else {
            return;
        };
        if !console.terminal {
            return;
        }
        let command = self.exec_input.read(cx).value().trim().to_string();
        if command.is_empty() {
            return;
        }
        let name = console.container.clone();
        let Some(workspace) = self.workspaces.get(self.active_workspace).cloned() else {
            return;
        };
        if workspace.version(self.engine).is_none() {
            self.status = "No engine available for exec".into();
            cx.notify();
            return;
        }
        let engine = self.engine;

        if let Some(console) = self.console.as_mut() {
            console.output.push_str(&format!("$ {command}\n"));
            console.loading = true;
        }
        self.exec_input
            .update(cx, |state, cx| state.set_value("", window, cx));
        self.status = format!("Running in {}…", name.as_ref()).into();
        cx.notify();

        let bg_name = name.clone();
        let bg_command = command.clone();
        let ui_name = name;
        let task = cx.spawn(async move |weak, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { backend::exec(&workspace, engine, &bg_name, &bg_command) })
                .await;

            let _ = weak.update(cx, |this, cx| {
                if let Some(console) = this.console.as_mut() {
                    if console.terminal && console.container == ui_name {
                        console.loading = false;
                        match result {
                            Ok(out) if out.trim().is_empty() => {
                                console.output.push_str("(no output)\n");
                            }
                            Ok(out) => {
                                console.output.push_str(out.trim_end());
                                console.output.push('\n');
                            }
                            Err(err) => {
                                console
                                    .output
                                    .push_str(&format!("error: {}\n", truncate(&err, 2000)));
                            }
                        }
                        cap_console(&mut console.output);
                    }
                }
                cx.notify();
            });
        });
        self._tasks.push(task);
    }

    pub fn set_status(&mut self, message: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.status = message.into();
        cx.notify();
    }

    pub fn load_demo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.name_input
            .update(cx, |s, cx| s.set_value("web-proxy", window, cx));
        self.image_input.update(cx, |s, cx| {
            s.set_value("docker.io/library/nginx:alpine", window, cx)
        });
        self.command_input
            .update(cx, |s, cx| s.set_value("", window, cx));
        self.workdir_input
            .update(cx, |s, cx| s.set_value("/usr/share/nginx/html", window, cx));
        self.user_input
            .update(cx, |s, cx| s.set_value("1000:1000", window, cx));
        self.labels_input.update(cx, |s, cx| {
            s.set_value("app=web-proxy,tier=edge", window, cx)
        });
        self.cpu_limit_input
            .update(cx, |s, cx| s.set_value("1.0", window, cx));
        self.mem_limit_input
            .update(cx, |s, cx| s.set_value("512m", window, cx));
        self.status = "Demo values loaded into the builder".into();
        cx.notify();
    }

    /// The live `podman run` / `docker run` preview.
    pub fn command_preview(&self, cx: &App) -> String {
        let engine = self.engine.binary();
        let args = self.deploy_args(cx);

        let mut out = format!("  {engine} {}", args[0]);
        for arg in &args[1..] {
            out.push_str(&format!(" \\\n    {arg}"));
        }
        out.push('\n');

        if self.engine == EngineKind::Podman && self.quadlet_switch {
            let name = self.name_input.read(cx).value();
            out.push_str(&format!(
                "\n  # quadlet → ~/.config/containers/systemd/{}.container\n",
                if name.is_empty() { "web-proxy" } else { &name }
            ));
        }

        out
    }

    fn deploy_args(&self, cx: &App) -> Vec<String> {
        let name = self.name_input.read(cx).value();
        let image = self.image_input.read(cx).value();
        let command = self.command_input.read(cx).value();
        let workdir = self.workdir_input.read(cx).value();
        let user = self.user_input.read(cx).value();
        let pod = self.pod_input.read(cx).value();
        let userns = self.userns_input.read(cx).value();
        let labels = self.labels_input.read(cx).value();
        let cpus = self.cpu_limit_input.read(cx).value();
        let shares = self.cpu_shares_input.read(cx).value();
        let memory = self.mem_limit_input.read(cx).value();
        let swap = self.swap_limit_input.read(cx).value();

        let mut args: Vec<String> = vec!["run".to_string(), "-d".to_string()];

        if !name.is_empty() {
            args.push("--name".into());
            args.push(name.to_string());
        }
        if !workdir.is_empty() {
            args.push("--workdir".into());
            args.push(workdir.to_string());
        }
        if !user.is_empty() {
            args.push("--user".into());
            args.push(user.to_string());
        }
        if !cpus.is_empty() {
            args.push("--cpus".into());
            args.push(cpus.to_string());
        }
        if !shares.is_empty() {
            args.push("--cpu-shares".into());
            args.push(shares.to_string());
        }
        if !memory.is_empty() {
            args.push("--memory".into());
            args.push(memory.to_string());
        }
        if !swap.is_empty() {
            args.push("--memory-swap".into());
            args.push(swap.to_string());
        }
        args.push("--restart".into());
        args.push(self.restart_policy.arg(self.engine).to_string());

        for (key, value) in &self.env_rows {
            let key = key.read(cx).value();
            let value = value.read(cx).value();
            if !key.is_empty() {
                args.push("--env".into());
                args.push(format!("{key}={value}"));
            }
        }
        if !labels.is_empty() {
            args.push("--label".into());
            args.push(labels.to_string());
        }
        if self.engine == EngineKind::Podman {
            if !pod.is_empty() {
                args.push("--pod".into());
                args.push(pod.to_string());
            }
            if !userns.is_empty() {
                args.push("--userns".into());
                args.push(userns.to_string());
            }
            if self.autoupdate_switch {
                args.push("--label".into());
                args.push("io.containers.autoupdate=registry".into());
            }
        }
        if self.readonly_switch {
            args.push("--read-only".into());
        }
        if self.privileged_switch {
            args.push("--privileged".into());
        }
        if !command.is_empty() {
            args.push(command.to_string());
        }
        args.push(image.to_string());

        args
    }

    pub fn deploy(&mut self, cx: &mut Context<Self>) {
        let Some(target) = self.current_target() else {
            self.status = "No engine available to deploy".into();
            cx.notify();
            return;
        };
        let args = self.deploy_args(cx);
        let name = self.name_input.read(cx).value().to_string();

        self.status = format!("Deploying {name}…").into();
        cx.notify();

        let task = cx.spawn(async move |weak, cx| {
            let result = cx
                .background_executor()
                .spawn(
                    async move { backend::run_detached(&target.workspace, target.engine, &args) },
                )
                .await;

            let _ = weak.update(cx, |this, cx| {
                match result {
                    Ok(_) => {
                        this.status = format!("Deployed {name} · {}", this.engine.label()).into();
                        this.navigate(Route::Containers, cx);
                        this.reload_containers(cx);
                    }
                    Err(err) => {
                        this.status = format!("Deploy failed: {}", truncate(&err, 260)).into();
                    }
                }
                cx.notify();
            });
        });
        self._tasks.push(task);
    }
}

fn input(
    window: &mut Window,
    cx: &mut Context<ContainO>,
    placeholder: &'static str,
    value: &'static str,
) -> Entity<InputState> {
    cx.new(|cx| {
        InputState::new(window, cx)
            .placeholder(placeholder)
            .default_value(value)
    })
}

fn push_history(buffer: &mut Vec<f32>, value: f32) {
    const CAP: usize = 48;
    buffer.push(value);
    if buffer.len() > CAP {
        buffer.remove(0);
    }
}

fn cap_console(text: &mut String) {
    const MAX: usize = 200_000;
    if text.len() <= MAX {
        return;
    }
    let mut cut = text.len() - MAX;
    while !text.is_char_boundary(cut) {
        cut += 1;
    }
    text.drain(..cut);
}

fn update_prune_items(items: &mut [PruneItem], report: &backend::StorageReport) {
    let stopped = report
        .containers_total
        .saturating_sub(report.containers_active);
    let unused_images = report.images_total.saturating_sub(report.images_active);

    set_prune(
        items,
        PruneKind::StoppedContainers,
        format!("{stopped} containers"),
        report.containers_reclaimable,
    );
    set_prune(
        items,
        PruneKind::DanglingImages,
        format!("{} images", report.dangling_images),
        0,
    );
    set_prune(
        items,
        PruneKind::UnusedImages,
        format!("{unused_images} images"),
        report.images_reclaimable,
    );
    set_prune(
        items,
        PruneKind::Volumes,
        format!("{} volumes", report.volumes_total),
        report.volumes_reclaimable,
    );
    set_prune(
        items,
        PruneKind::Networks,
        format!("{} networks", report.networks_total),
        0,
    );
    set_prune(
        items,
        PruneKind::BuilderCache,
        "engine cache".to_string(),
        report.cache_reclaimable,
    );
    set_prune(
        items,
        PruneKind::BuildkitCache,
        "buildx cache".to_string(),
        0,
    );
    set_prune(
        items,
        PruneKind::SystemPrune,
        "Full cleanup".to_string(),
        report.total_reclaimable(),
    );
}

fn set_prune(items: &mut [PruneItem], kind: PruneKind, detail: String, bytes: u64) {
    if let Some(item) = items.get_mut(kind.index()) {
        item.detail = detail;
        item.size = format_bytes(bytes);
        item.size_bytes = bytes;
    }
}

fn truncate(text: &str, max: usize) -> String {
    let mut cleaned = text.replace(['\r', '\n'], " ");
    cleaned = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    if cleaned.chars().count() > max {
        cleaned = cleaned.chars().take(max).collect::<String>();
        cleaned.push('…');
    }
    cleaned
}

impl Render for ContainO {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let content = match self.route {
            Route::Containers => pages::containers::render(self, window, cx),
            Route::Images => pages::images::render(self, window, cx),
            Route::Deploy => pages::deploy::render(self, window, cx),
            Route::Maintenance => pages::maintenance::render(self, window, cx),
            Route::Settings => pages::settings::render(self, window, cx),
            other => pages::placeholder::render(self, other, cx),
        };

        div()
            .flex()
            .size_full()
            .bg(self.canvas_bg())
            .text_color(theme::c(theme::TEXT))
            .child(sidebar::render(self, window, cx))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .child(header::render(self, window, cx))
                    .child(
                        div()
                            .id("content-scroll")
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .child(content),
                    ),
            )
    }
}
