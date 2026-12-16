pub mod inspector_drawer;
pub mod sidebar;
pub mod title_bar;

use gpui_kit::assets::IconName;
use gpui_kit::component::input::InputState;
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AppContext, Context, Entity, FocusHandle, Focusable, InteractiveElement, IntoElement,
    MouseButton, MouseMoveEvent, MouseUpEvent, ParentElement, Render, Styled, Window, div, px,
};
use podpane_core::model::{ContainerId, ImageId, SshAuthMethod};
use podpane_core::safety::WriteLockMode;
use podpane_engine::{EngineError, SessionKey, SessionKind, SshRuntimeCredentials};
use zeroize::Zeroizing;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContainerBulkAction {
    Start,
    Stop,
    Restart,
}

use crate::components::{BadgeTone, IconButton, PaneButton, StatusBadge, WriteLockPill};
use crate::features::{
    containers::render_containers, deploy::render_deploy, home::render_home, images::render_images,
    monitoring::render_monitoring, networks::render_networks, pods::render_pods,
    settings::render_settings, topology::render_topology, volumes::render_volumes,
};
use crate::overlays::{OverlayInputs, render_active_overlay};
use crate::state::{ActiveOverlay, AppRoute, AppState, SettingsTab};
use crate::theme::{PodpaneThemeExt, cycle_theme};
use crate::{
    CloseOverlay, OpenCommandPalette, OpenSettings, ToggleDrawer, ToggleSidebar, ToggleTheme,
};

pub struct AppRoot {
    pub state: Entity<AppState>,
    focus_handle: FocusHandle,
    pub command_input: Entity<InputState>,
    pub ssh_alias_input: Entity<InputState>,
    pub ssh_host_input: Entity<InputState>,
    pub ssh_port_input: Entity<InputState>,
    pub ssh_user_input: Entity<InputState>,
    pub ssh_key_path_input: Entity<InputState>,
    pub ssh_passphrase_input: Entity<InputState>,
    pub ssh_password_input: Entity<InputState>,
    pub workload_search_input: Entity<InputState>,
    pub pull_image_input: Entity<InputState>,
    pub pull_platform_input: Entity<InputState>,
    pub volume_name_input: Entity<InputState>,
    pub network_name_input: Entity<InputState>,
    pub network_subnet_input: Entity<InputState>,
    pub network_gateway_input: Entity<InputState>,
    pub pod_name_input: Entity<InputState>,
    pub pod_port_input: Entity<InputState>,
    pub git_url_input: Entity<InputState>,
    pub git_branch_input: Entity<InputState>,
    pub git_target_dir_input: Entity<InputState>,
    pub theme_json_input: Entity<InputState>,
    pub registry_host_input: Entity<InputState>,
    pub registry_user_input: Entity<InputState>,
    pub registry_secret_input: Entity<InputState>,
    pub custom_accent_input: Entity<InputState>,
    pub host_rename_input: Entity<InputState>,
}

impl std::fmt::Debug for AppRoot {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AppRoot").finish_non_exhaustive()
    }
}

impl AppRoot {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let state = cx.new(|_| AppState::new());
        let command_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Search or jump..."));
        let ssh_alias_input = cx.new(|cx| InputState::new(window, cx).placeholder("my-vps-01"));
        let ssh_host_input = cx.new(|cx| InputState::new(window, cx).placeholder("172.104.92.18"));
        let ssh_port_input = cx.new(|cx| {
            let mut input = InputState::new(window, cx).placeholder("22");
            input.set_value("22", window, cx);
            input
        });
        let ssh_user_input = cx.new(|cx| InputState::new(window, cx).placeholder("deploy"));
        let ssh_key_path_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("~/.ssh/id_ed25519"));
        let ssh_passphrase_input = cx.new(|cx| {
            InputState::new(window, cx)
                .masked(true)
                .placeholder("Passphrase (optional)")
        });
        let ssh_password_input = cx.new(|cx| {
            InputState::new(window, cx)
                .masked(true)
                .placeholder("SSH password")
        });
        let workload_search_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Filter by name, image, port..."));
        let pull_image_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("nginx:alpine or ghcr.io/org/app:v1")
        });
        let pull_platform_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("linux/amd64 (optional)"));
        let volume_name_input = cx.new(|cx| InputState::new(window, cx).placeholder("app_data"));
        let network_name_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("app_internal"));
        let network_subnet_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("172.24.0.0/16"));
        let network_gateway_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("172.24.0.1"));
        let pod_name_input = cx.new(|cx| InputState::new(window, cx).placeholder("web-pod"));
        let pod_port_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("127.0.0.1:8080:8080"));
        let git_url_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("https://github.com/org/repo.git"));
        let git_branch_input = cx.new(|cx| InputState::new(window, cx).placeholder("main"));
        let git_target_dir_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("/srv/stacks/repo"));
        let theme_json_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Paste Podpane Theme JSON..."));
        let registry_host_input = cx.new(|cx| InputState::new(window, cx).placeholder("ghcr.io"));
        let registry_user_input = cx.new(|cx| InputState::new(window, cx).placeholder("username"));
        let registry_secret_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("PAT / password (saved to OS Keyring)")
        });
        let custom_accent_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Accent #RRGGBB"));
        let host_rename_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Host display name"));

        Self {
            state,
            focus_handle: cx.focus_handle(),
            command_input,
            ssh_alias_input,
            ssh_host_input,
            ssh_port_input,
            ssh_user_input,
            ssh_key_path_input,
            ssh_passphrase_input,
            ssh_password_input,
            workload_search_input,
            pull_image_input,
            pull_platform_input,
            volume_name_input,
            network_name_input,
            network_subnet_input,
            network_gateway_input,
            pod_name_input,
            pod_port_input,
            git_url_input,
            git_branch_input,
            git_target_dir_input,
            theme_json_input,
            registry_host_input,
            registry_user_input,
            registry_secret_input,
            custom_accent_input,
            host_rename_input,
        }
    }

    pub fn state(&self) -> &Entity<AppState> {
        &self.state
    }

    pub fn trigger_host_refresh(&mut self, cx: &mut Context<Self>) {
        let (host_opt, engine_opt, has_cached) = {
            let s = self.state.read(cx);
            let cached = s
                .active_host()
                .is_some_and(|h| s.host_snapshots.contains_key(&h.id) || !s.containers.is_empty());
            (s.active_host().cloned(), s.engine.clone(), cached)
        };
        let (Some(host), Some(engine)) = (host_opt, engine_opt) else {
            return;
        };

        let host_label = host.label.clone();
        if !has_cached {
            let loading_msg = match &host.transport {
                podpane_core::model::HostTransport::WslDistro { distro_name, .. } => format!(
                    "Starting & connecting to WSL2 distro {distro_name} (cold boot may take ~15s)..."
                ),
                podpane_core::model::HostTransport::RemoteSsh { hostname, .. } => {
                    format!("Connecting via SSH to {hostname} & probing container socket...")
                }
                _ => format!("Connecting to {host_label}..."),
            };
            self.state.update(cx, |s, _| {
                s.host_loading = true;
                s.loading_message = Some(loading_msg);
            });
            cx.notify();
        }

        let task = cx
            .background_executor()
            .spawn(async move { engine.probe_and_snapshot(&host) });
        cx.spawn(async move |this, cx| {
            let snapshot = task.await;
            let _ = this.update(cx, |app_root, cx| {
                app_root.state.update(cx, |s, _| {
                    s.apply_host_snapshot(snapshot);
                });
                cx.notify();
            });
        })
        .detach();
    }

    pub fn trigger_container_inspect(&mut self, id: ContainerId, cx: &mut Context<Self>) {
        let (host_opt, engine_opt) = {
            let s = self.state.read(cx);
            (s.active_host().cloned(), s.engine.clone())
        };
        self.state.update(cx, |s, _| {
            s.open_container_inspect_local(&id);
        });
        cx.notify();

        let (Some(host), Some(engine)) = (host_opt, engine_opt) else {
            return;
        };
        let task = cx.background_executor().spawn(async move {
            let inspect = engine.inspect_container(&host, &id).ok()?;
            let diff = engine.container_changes(&host, &id).unwrap_or_default();
            Some((id, inspect, diff))
        });
        cx.spawn(async move |this, cx| {
            if let Some((id, inspect, diff)) = task.await {
                let _ = this.update(cx, |app_root, cx| {
                    app_root.state.update(cx, |s, _| {
                        s.apply_container_inspect_result(&id, inspect, diff);
                    });
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn trigger_image_inspect(&mut self, id: ImageId, cx: &mut Context<Self>) {
        let (host_opt, engine_opt) = {
            let s = self.state.read(cx);
            (s.active_host().cloned(), s.engine.clone())
        };
        self.state.update(cx, |s, _| {
            s.open_image_inspect_local(&id);
        });
        cx.notify();

        let (Some(host), Some(engine)) = (host_opt, engine_opt) else {
            return;
        };
        let task = cx
            .background_executor()
            .spawn(async move { engine.inspect_image(&host, &id).ok().map(|p| (id, p)) });
        cx.spawn(async move |this, cx| {
            if let Some((id, (inspect, layers))) = task.await {
                let _ = this.update(cx, |app_root, cx| {
                    app_root.state.update(cx, |s, _| {
                        s.apply_image_inspect_result(&id, inspect, layers);
                    });
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn trigger_container_logs(
        &mut self,
        id: ContainerId,
        name: String,
        cx: &mut Context<Self>,
    ) {
        let (host_opt, engine_opt) = {
            let s = self.state.read(cx);
            (s.active_host().cloned(), s.engine.clone())
        };
        let Some(host) = host_opt else {
            return;
        };
        let key = SessionKey::new(host.id.clone(), SessionKind::ContainerLogs, id.as_str());
        let title = format!("Logs · {name}");
        self.state.update(cx, |s, _| {
            s.open_session(key.clone(), title);
            s.push_session_line(&key, format!("# fetching logs for {name}..."));
        });
        cx.notify();

        let Some(engine) = engine_opt else {
            return;
        };
        let key_done = key;
        let task = cx
            .background_executor()
            .spawn(async move { engine.fetch_container_logs(&host, &id, 100) });
        cx.spawn(async move |this, cx| {
            let res = task.await;
            let _ = this.update(cx, |app_root, cx| {
                app_root.state.update(cx, |s, _| match res {
                    Ok(lines) => {
                        for line in lines {
                            s.push_session_line(&key_done, line);
                        }
                    }
                    Err(err) => {
                        s.push_session_line(&key_done, format!("# error: {err}"));
                    }
                });
                cx.notify();
            });
        })
        .detach();
    }

    pub fn trigger_containers_action(
        &mut self,
        ids: Vec<ContainerId>,
        action: ContainerBulkAction,
        cx: &mut Context<Self>,
    ) {
        if ids.is_empty() {
            return;
        }
        let (host_opt, engine_opt) = {
            let s = self.state.read(cx);
            (s.active_host().cloned(), s.engine.clone())
        };
        let (Some(host), Some(engine)) = (host_opt, engine_opt) else {
            return;
        };
        let task = cx.background_executor().spawn(async move {
            for id in &ids {
                let res = match action {
                    ContainerBulkAction::Start => engine.start_container(&host, id),
                    ContainerBulkAction::Stop => engine.stop_container(&host, id),
                    ContainerBulkAction::Restart => engine.restart_container(&host, id),
                };
                res?;
            }
            Ok(())
        });
        cx.spawn(async move |this, cx| {
            let res = task.await;
            let _ = this.update(cx, |app_root, cx| {
                match res {
                    Ok(()) => app_root.trigger_host_refresh(cx),
                    Err(EngineError::WriteLocked { .. }) => {
                        app_root.state.update(cx, |s, _| {
                            s.active_overlay = ActiveOverlay::SafeModeUnlock;
                        });
                    }
                    Err(err) => {
                        app_root.state.update(cx, |s, _| {
                            s.status_notice = Some(err.to_string());
                        });
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn trigger_wsl_toggle(&mut self, distro: String, start: bool, cx: &mut Context<Self>) {
        let engine_opt = self.state.read(cx).engine.clone();
        let Some(engine) = engine_opt else {
            return;
        };
        self.state.update(cx, |s, _| {
            s.status_notice = Some(if start {
                format!("Starting WSL2 distro {distro}...")
            } else {
                format!("Stopping WSL2 distro {distro}...")
            });
        });
        cx.notify();

        let task = cx.background_executor().spawn(async move {
            if start {
                engine.start_wsl_distro(&distro)
            } else {
                engine.stop_wsl_distro(&distro)
            }
        });
        cx.spawn(async move |this, cx| {
            let res = task.await;
            let _ = this.update(cx, |app_root, cx| {
                match res {
                    Ok(()) => app_root.trigger_host_refresh(cx),
                    Err(diag) => {
                        app_root.state.update(cx, |s, _| {
                            s.active_diagnostic = Some(*diag);
                            s.active_overlay = ActiveOverlay::EngineError;
                        });
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn trigger_update_check(&mut self, cx: &mut Context<Self>) {
        let engine_opt = self.state.read(cx).engine.clone();
        let Some(engine) = engine_opt else {
            self.state.update(cx, |s, _| s.check_for_updates_manual());
            cx.notify();
            return;
        };

        self.state.update(cx, |s, _| {
            s.update_checking = true;
            s.update_check_status = "Checking GitHub releases...".to_string();
        });
        cx.notify();

        let task = cx
            .background_executor()
            .spawn(async move { engine.check_latest_release() });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |app_root, cx| {
                app_root.state.update(cx, |s, _| {
                    s.apply_update_check_result(result);
                });
                cx.notify();
            });
        })
        .detach();
    }

    pub fn clear_ssh_secret_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.ssh_passphrase_input.update(cx, |i, cx| {
            i.set_value("", window, cx);
        });
        self.ssh_password_input.update(cx, |i, cx| {
            i.set_value("", window, cx);
        });
    }

    pub fn trigger_enable_podman_socket(&mut self, cx: &mut Context<Self>) {
        let (host_opt, engine_opt) = {
            let s = self.state.read(cx);
            (s.active_host().cloned(), s.engine.clone())
        };
        let (Some(host), Some(engine)) = (host_opt, engine_opt) else {
            return;
        };

        let host_label = host.label.clone();
        self.state.update(cx, |s, _| {
            s.host_loading = true;
            s.loading_message = Some(format!(
                "Enabling podman.socket on {host_label} (systemctl --user enable --now podman.socket)..."
            ));
        });
        cx.notify();

        let task = cx.background_executor().spawn(async move {
            engine.exec_host_command(&host, "systemctl --user enable --now podman.socket")
        });
        cx.spawn(async move |this, cx| {
            let res = task.await;
            let _ = this.update(cx, |app_root, cx| {
                match res {
                    Ok(exec) if exec.exit_code == 0 => {
                        app_root.state.update(cx, |s, _| {
                            s.status_notice =
                                Some(format!("Podman user socket enabled on {host_label}"));
                        });
                    }
                    Ok(exec) => {
                        let detail = if exec.stderr.trim().is_empty() {
                            format!("exit code {}", exec.exit_code)
                        } else {
                            exec.stderr.trim().to_string()
                        };
                        app_root.state.update(cx, |s, _| {
                            s.status_notice = Some(format!(
                                "Failed to enable podman.socket on {host_label}: {detail}"
                            ));
                        });
                    }
                    Err(err) => {
                        app_root.state.update(cx, |s, _| {
                            s.status_notice = Some(format!(
                                "Failed to enable podman.socket on {host_label}: {err}"
                            ));
                        });
                    }
                }
                app_root.trigger_host_refresh(cx);
            });
        })
        .detach();
    }

    pub fn trigger_ssh_test(&mut self, cx: &mut Context<Self>) {
        let alias_raw = self.ssh_alias_input.read(cx).value().trim().to_string();
        let hostname = self.ssh_host_input.read(cx).value().trim().to_string();
        let port = self
            .ssh_port_input
            .read(cx)
            .value()
            .trim()
            .parse::<u16>()
            .unwrap_or(22);
        let user_raw = self.ssh_user_input.read(cx).value().trim().to_string();
        let key_path_raw = self.ssh_key_path_input.read(cx).value().trim().to_string();
        let passphrase_raw = self.ssh_passphrase_input.read(cx).value().to_string();
        let password_raw = self.ssh_password_input.read(cx).value().to_string();

        if hostname.is_empty() {
            self.state.update(cx, |s, _| {
                s.ssh_test_feedback =
                    Some(Err("Host / IP is required before testing.".to_string()));
            });
            cx.notify();
            return;
        }

        let alias = if alias_raw.is_empty() {
            hostname.clone()
        } else {
            alias_raw
        };
        let user = if user_raw.is_empty() {
            "root".to_string()
        } else {
            user_raw
        };
        let (method, engine_opt) = {
            let s = self.state.read(cx);
            (s.ssh_auth_method, s.engine.clone())
        };

        if method == SshAuthMethod::KeyFile && key_path_raw.is_empty() {
            self.state.update(cx, |s, _| {
                s.ssh_test_feedback = Some(Err(
                    "Private key path is required for SSH Key authentication.".to_string(),
                ));
            });
            cx.notify();
            return;
        }
        if method == SshAuthMethod::Password && password_raw.is_empty() {
            self.state.update(cx, |s, _| {
                s.ssh_test_feedback = Some(Err(
                    "Password is required for Password authentication.".to_string(),
                ));
            });
            cx.notify();
            return;
        }

        let Some(engine) = engine_opt else {
            self.state.update(cx, |s, _| {
                s.ssh_test_feedback = Some(Err("Engine runtime unavailable.".to_string()));
            });
            cx.notify();
            return;
        };

        let identity_file =
            (!key_path_raw.is_empty()).then(|| std::path::PathBuf::from(key_path_raw));
        let profile =
            AppState::build_temp_ssh_profile(alias, hostname, port, user, method, identity_file);
        let creds = SshRuntimeCredentials {
            method,
            passphrase: (!passphrase_raw.is_empty()).then(|| Zeroizing::new(passphrase_raw)),
            password: (!password_raw.is_empty()).then(|| Zeroizing::new(password_raw)),
        };

        self.state.update(cx, |s, _| {
            s.ssh_testing = true;
            s.ssh_test_feedback = None;
        });
        cx.notify();

        let profile_for_task = profile.clone();
        let task = cx
            .background_executor()
            .spawn(async move { engine.test_ssh_connection_with_creds(&profile_for_task, creds) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |app_root, cx| {
                app_root.state.update(cx, |s, _| {
                    s.apply_ssh_test_result(&profile, result);
                });
                cx.notify();
            });
        })
        .detach();
    }
}

impl Focusable for AppRoot {
    fn focus_handle(&self, _cx: &gpui_kit::App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for AppRoot {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let state_snapshot = self.state.read(cx).clone();
        let theme_state = cx.podpane_theme();
        let tokens = theme_state.tokens.clone();
        let window_bg = theme_state.window_background();
        let is_remote_ssh = state_snapshot
            .active_host()
            .is_some_and(podpane_core::model::HostProfile::is_remote_ssh);

        let overlay_inputs = OverlayInputs {
            command_input: self.command_input.clone(),
            ssh_alias_input: self.ssh_alias_input.clone(),
            ssh_host_input: self.ssh_host_input.clone(),
            ssh_port_input: self.ssh_port_input.clone(),
            ssh_user_input: self.ssh_user_input.clone(),
            ssh_key_path_input: self.ssh_key_path_input.clone(),
            ssh_passphrase_input: self.ssh_passphrase_input.clone(),
            ssh_password_input: self.ssh_password_input.clone(),
            pull_image_input: self.pull_image_input.clone(),
            pull_platform_input: self.pull_platform_input.clone(),
            volume_name_input: self.volume_name_input.clone(),
            network_name_input: self.network_name_input.clone(),
            network_subnet_input: self.network_subnet_input.clone(),
            network_gateway_input: self.network_gateway_input.clone(),
            pod_name_input: self.pod_name_input.clone(),
            pod_port_input: self.pod_port_input.clone(),
            git_url_input: self.git_url_input.clone(),
            git_branch_input: self.git_branch_input.clone(),
            git_target_dir_input: self.git_target_dir_input.clone(),
            theme_json_input: self.theme_json_input.clone(),
            registry_host_input: self.registry_host_input.clone(),
            registry_user_input: self.registry_user_input.clone(),
            registry_secret_input: self.registry_secret_input.clone(),
            custom_accent_input: self.custom_accent_input.clone(),
            host_rename_input: self.host_rename_input.clone(),
        };

        let body_content = match state_snapshot.active_route {
            AppRoute::Home => render_home(&state_snapshot, cx),
            AppRoute::Containers => render_containers(&state_snapshot, cx),
            AppRoute::PodsQuadlets => render_pods(&state_snapshot, cx),
            AppRoute::Deploy => render_deploy(&state_snapshot, cx),
            AppRoute::Images => render_images(&state_snapshot, cx),
            AppRoute::Volumes => render_volumes(&state_snapshot, cx),
            AppRoute::Networks => render_networks(&state_snapshot, cx),
            AppRoute::Monitoring => render_monitoring(&state_snapshot, cx),
            AppRoute::Topology => render_topology(&state_snapshot, cx),
            AppRoute::Settings(tab) => render_settings(&state_snapshot, tab, &overlay_inputs, cx),
        };

        let is_topology = state_snapshot.active_route == AppRoute::Topology;
        let title_bar = title_bar::render_window_title_bar(&state_snapshot, cx).into_any_element();
        let sidebar = sidebar::render_sidebar(&state_snapshot, cx).into_any_element();
        let drawer = inspector_drawer::render_inspector_drawer(&state_snapshot, _window, cx)
            .into_any_element();
        let overlay = render_active_overlay(&state_snapshot, &overlay_inputs, cx);

        let on_toggle_sidebar = cx.listener(|this, _: &ToggleSidebar, _, cx| {
            this.state.update(cx, |s, _| s.toggle_sidebar());
            cx.notify();
        });
        let on_open_palette = cx.listener(|this, _: &OpenCommandPalette, window, cx| {
            let will_open = this.state.read(cx).active_overlay != ActiveOverlay::CommandPalette;
            this.state.update(cx, |s, _| {
                s.active_overlay = if will_open {
                    ActiveOverlay::CommandPalette
                } else {
                    ActiveOverlay::None
                };
            });
            if will_open {
                this.command_input.update(cx, |i, cx| {
                    i.set_value("", window, cx);
                    i.focus(window, cx);
                });
            }
            cx.notify();
        });
        let on_toggle_theme = cx.listener(|_, _: &ToggleTheme, window, cx| {
            cycle_theme(window, cx);
            cx.notify();
        });
        let on_open_settings = cx.listener(|this, _: &OpenSettings, _, cx| {
            this.state.update(cx, |s, _| {
                s.navigate(AppRoute::Settings(SettingsTab::Appearance))
            });
            cx.notify();
        });
        let on_toggle_drawer = cx.listener(|this, _: &ToggleDrawer, _, cx| {
            this.state.update(cx, |s, _| s.toggle_drawer());
            cx.notify();
        });
        let on_close_overlay = cx.listener(|this, _: &CloseOverlay, window, cx| {
            let current = this.state.read(cx).active_overlay;
            if current != ActiveOverlay::None {
                this.state.update(cx, |s, _| {
                    s.close_overlay();
                    s.ssh_test_feedback = None;
                });
                if current == ActiveOverlay::ConnectHost {
                    this.clear_ssh_secret_inputs(window, cx);
                }
                this.focus_handle.focus(window, cx);
                cx.notify();
            }
        });
        let on_write_lock_click = cx.listener(|this, _, _, cx| {
            this.state.update(cx, |s, _| {
                if s.write_lock == WriteLockMode::ReadOnly {
                    s.active_overlay = ActiveOverlay::SafeModeUnlock;
                } else {
                    s.lock_safe_mode();
                }
            });
            cx.notify();
        });
        let on_deploy_click = cx.listener(|this, _, _, cx| {
            this.state.update(cx, |s, _| {
                s.navigate(AppRoute::Deploy);
            });
            cx.notify();
        });

        let on_drawer_drag_move = cx.listener(|this, event: &MouseMoveEvent, window, cx| {
            let resizing = this.state.read(cx).drawer_resizing;
            if resizing {
                let current_y = f32::from(event.position.y);
                let viewport_h = f32::from(window.viewport_size().height);
                this.state.update(cx, |s, _| {
                    let delta = s.drawer_drag_start_y - current_y;
                    let target = s.drawer_drag_start_height + delta;
                    s.set_drawer_height_clamped(target, viewport_h);
                });
                cx.notify();
            }
        });
        let on_drawer_drag_up = cx.listener(|this, _: &MouseUpEvent, _, cx| {
            if this.state.read(cx).drawer_resizing {
                this.state.update(cx, |s, _| {
                    s.drawer_resizing = false;
                });
                cx.notify();
            }
        });

        div()
            .id("app-root")
            .track_focus(&self.focus_handle)
            .size_full()
            .relative()
            .bg(window_bg)
            .font_family("Plus Jakarta Sans")
            .text_color(tokens.text_primary)
            .on_mouse_move(on_drawer_drag_move)
            .on_mouse_up(MouseButton::Left, on_drawer_drag_up)
            .on_action(on_toggle_sidebar)
            .on_action(on_open_palette)
            .on_action(on_toggle_theme)
            .on_action(on_open_settings)
            .on_action(on_toggle_drawer)
            .on_action(on_close_overlay)
            .flex()
            .flex_col()
            .child(title_bar)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .flex()
                    .child(sidebar)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .pt(px(2.0))
                            .pr(px(10.0))
                            .pb(px(10.0))
                            .child(
                                div()
                                    .id("app-shell")
                                    .size_full()
                                    .rounded(tokens.radius_shell)
                                    .bg(tokens.bg_shell)
                                    .border_1()
                                    .border_color(tokens.line_hairline)
                                    .overflow_hidden()
                                    .flex()
                                    .flex_col()
                                    .child(
                                        div()
                                            .h(px(46.0))
                                            .w_full()
                                            .px(px(20.0))
                                            .border_b_1()
                                            .border_color(tokens.line_hairline)
                                            .flex()
                                            .items_center()
                                            .justify_between()
                                            .flex_shrink_0()
                                            .child(
                                                div()
                                                    .text_size(px(15.0))
                                                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                                    .text_color(tokens.text_primary)
                                                    .child(state_snapshot.active_route.title()),
                                            )
                                            .child(
                                                div()
                                                    .flex()
                                                    .items_center()
                                                    .gap(px(8.0))
                                                    .when(state_snapshot.host_loading, |actions| {
                                                        let msg = state_snapshot
                                                            .loading_message
                                                            .clone()
                                                            .unwrap_or_else(|| {
                                                                "Connecting...".to_string()
                                                            });
                                                        actions.child(StatusBadge::new(
                                                            msg,
                                                            BadgeTone::Accent,
                                                        ))
                                                    })
                                                    .when(is_remote_ssh, |actions| {
                                                        actions.child(
                                                            WriteLockPill::new(
                                                                "header-write-lock-pill",
                                                                state_snapshot.write_lock,
                                                            )
                                                            .on_click(on_write_lock_click),
                                                        )
                                                    })
                                                    .child(
                                                        PaneButton::new(
                                                            "header-deploy-btn",
                                                            "Deploy",
                                                        )
                                                        .primary()
                                                        .compact_height()
                                                        .icon(IconName::Plus)
                                                        .on_click(on_deploy_click),
                                                    ),
                                            ),
                                    )
                                    .when_some(
                                        state_snapshot.status_notice.clone(),
                                        |shell, notice| {
                                            let lower = notice.to_ascii_lowercase();
                                            let is_error = lower.contains("error")
                                                || lower.contains("failed")
                                                || lower.contains("timed out")
                                                || lower.contains("unavailable")
                                                || lower.contains("could not")
                                                || lower.contains("unable");
                                            let is_warn = lower.contains("blocked")
                                                || lower.contains("read-only");
                                            let (bg, border, fg) = if is_error {
                                                (
                                                    tokens.status_rose_soft,
                                                    tokens.status_rose,
                                                    tokens.status_rose,
                                                )
                                            } else if is_warn {
                                                (
                                                    tokens.status_amber_soft,
                                                    tokens.status_amber_line,
                                                    tokens.status_amber,
                                                )
                                            } else {
                                                (
                                                    tokens.accent_soft,
                                                    tokens.line_strong,
                                                    tokens.text_primary,
                                                )
                                            };
                                            shell.child(
                                                div()
                                                    .id("status-notice-banner")
                                                    .w_full()
                                                    .px(px(20.0))
                                                    .py(px(7.0))
                                                    .bg(bg)
                                                    .border_b_1()
                                                    .border_color(border)
                                                    .flex()
                                                    .items_center()
                                                    .justify_between()
                                                    .gap(px(10.0))
                                                    .flex_shrink_0()
                                                    .child(
                                                        div()
                                                            .text_size(px(12.0))
                                                            .text_color(fg)
                                                            .child(notice),
                                                    )
                                                    .child(
                                                        IconButton::new(
                                                            "dismiss-status-notice",
                                                            IconName::X,
                                                        )
                                                        .on_click(cx.listener(|this, _, _, cx| {
                                                            this.state.update(cx, |s, _| {
                                                                s.status_notice = None;
                                                            });
                                                            cx.notify();
                                                        })),
                                                    ),
                                            )
                                        },
                                    )
                                    .child(
                                        div()
                                            .id("main-viewport")
                                            .flex_1()
                                            .min_h_0()
                                            .w_full()
                                            .overflow_y_scrollbar()
                                            .child(
                                                div()
                                                    .w_full()
                                                    .min_h_full()
                                                    .when(!is_topology, |c| {
                                                        c.px(px(20.0)).py(px(16.0))
                                                    })
                                                    .flex()
                                                    .flex_col()
                                                    .child(body_content),
                                            ),
                                    )
                                    .child(drawer),
                            ),
                    ),
            )
            .when_some(overlay, |root, ov| root.child(ov))
    }
}
