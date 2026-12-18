use std::path::PathBuf;

use gpui_kit::{Context, Window};
use podpane_core::model::{
    DiagnosticError, HostId, HostProfile, HostStatus, HostTransport, SshAuthMethod,
};
use podpane_engine::{EngineManager, HostSnapshot, SshRuntimeCredentials};
use podpane_platform::ssh::expand_tilde_path;
use zeroize::Zeroizing;

use crate::shell::AppRoot;
use crate::shell::actions::schedule_toast_dismiss;
use crate::state::{ActiveOverlay, ConnectHostMode, NotificationSeverity};

impl AppRoot {
    fn host_needs_ssh_password(host: &HostProfile, engine: &EngineManager) -> bool {
        matches!(
            &host.transport,
            HostTransport::RemoteSsh {
                alias,
                auth_method: SshAuthMethod::Password,
                ..
            } if !engine.ssh_password_available(&host.id, alias)
        )
    }

    fn ssh_prompt_detail(host: &HostProfile) -> String {
        match &host.transport {
            HostTransport::RemoteSsh {
                alias,
                user,
                hostname,
                port,
                ..
            } => format!(
                "Enter the SSH password for {user}@{hostname}:{port} ({alias}). It is kept only for this session unless you enable Remember in OS Keychain."
            ),
            _ => "Enter the SSH password to authenticate this host.".to_string(),
        }
    }

    fn show_ssh_password_prompt(&mut self, host_id: &HostId, cx: &mut Context<Self>) {
        self.state.update(cx, |s, _| {
            if let Some(host) = s.hosts.iter_mut().find(|h| &h.id == host_id) {
                host.status = HostStatus::Stopped;
            }
            s.host_loading = false;
            s.loading_message = None;
            s.ssh_password_prompt_host_id = Some(host_id.clone());
            s.ssh_password_prompt_remember = false;
            s.active_overlay = ActiveOverlay::SshPasswordPrompt;
        });
        cx.notify();
    }

    fn require_ssh_password(&mut self, host: &HostProfile, cx: &mut Context<Self>) {
        self.show_ssh_password_prompt(&host.id, cx);
        let title = format!("SSH password required for {}", host.label);
        let detail = Self::ssh_prompt_detail(host);
        self.state.update(cx, |s, _| {
            s.push_notification(NotificationSeverity::Warning, title, detail);
        });
        cx.notify();
    }

    fn handle_probe_result(
        &mut self,
        host: &HostProfile,
        toast_id: &str,
        show_progress_toast: bool,
        snapshot: &HostSnapshot,
        cx: &mut Context<Self>,
    ) {
        let host_label = host.label.clone();
        match &snapshot.status {
            HostStatus::Connected { .. } => {
                if show_progress_toast {
                    let detail = snapshot.runtime_version.clone();
                    self.state.update(cx, |s, _| {
                        s.finish_background_task_success(
                            toast_id,
                            format!("Connected to {host_label}"),
                            detail,
                        );
                    });
                    schedule_toast_dismiss(cx, toast_id.to_string(), 4);
                }
            }
            HostStatus::SocketInactive => {
                if show_progress_toast {
                    self.state.update(cx, |s, _| {
                        s.finish_background_task_error(
                            toast_id,
                            format!("Socket inactive on {host_label}"),
                            "Start or enable the container socket on this host.".to_string(),
                        );
                    });
                    schedule_toast_dismiss(cx, toast_id.to_string(), 7);
                }
            }
            HostStatus::Error(diag) => {
                let raw_lower = diag.raw_message.to_ascii_lowercase();
                let needs_ssh_prompt = host.is_remote_ssh()
                    && (diag.code == "AUTH_FAILED"
                        || raw_lower.contains("password")
                        || raw_lower.contains("auth"));
                if needs_ssh_prompt {
                    if show_progress_toast {
                        let detail = diag.raw_message.clone();
                        self.state.update(cx, |s, _| {
                            s.finish_background_task_error(
                                toast_id,
                                format!("Authentication required for {host_label}"),
                                detail,
                            );
                        });
                        self.show_ssh_password_prompt(&host.id, cx);
                        schedule_toast_dismiss(cx, toast_id.to_string(), 7);
                    } else {
                        let title = format!("Authentication required for {host_label}");
                        let detail = diag.raw_message.clone();
                        self.state.update(cx, |s, _| {
                            s.push_notification(NotificationSeverity::Error, title, detail);
                        });
                        self.show_ssh_password_prompt(&host.id, cx);
                    }
                } else if show_progress_toast {
                    let detail = diag.raw_message.clone();
                    self.state.update(cx, |s, _| {
                        s.finish_background_task_error(
                            toast_id,
                            format!("Failed to connect to {host_label}"),
                            detail,
                        );
                    });
                    schedule_toast_dismiss(cx, toast_id.to_string(), 8);
                }
            }
            HostStatus::Stopped | HostStatus::Reconnecting { .. } => {
                if show_progress_toast {
                    self.state.update(cx, |s, _| {
                        s.finish_background_task_success(
                            toast_id,
                            format!("{host_label} is stopped"),
                            Some(
                                "Start the WSL2 distro or reconnect the host to load workloads."
                                    .to_string(),
                            ),
                        );
                    });
                    schedule_toast_dismiss(cx, toast_id.to_string(), 5);
                }
            }
        }
    }

    pub fn start_live_telemetry_loop(&mut self, cx: &mut Context<Self>) {
        if self._telemetry_poll_task.is_some() {
            return;
        }
        self._telemetry_poll_task = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_secs(5))
                    .await;
                let alive = this
                    .update(cx, |app_root, cx| {
                        let connected = app_root
                            .state
                            .read(cx)
                            .active_host()
                            .is_some_and(|h| matches!(h.status, HostStatus::Connected { .. }));
                        if connected && !app_root.refresh_in_flight {
                            app_root.run_host_refresh_inner(false, cx);
                        }
                    })
                    .is_ok();
                if !alive {
                    break;
                }
            }
        }));
    }

    pub fn trigger_host_refresh(&mut self, cx: &mut Context<Self>) {
        self.run_host_refresh_inner(true, cx);
    }

    pub fn run_host_refresh_inner(&mut self, show_progress_toast: bool, cx: &mut Context<Self>) {
        if self.refresh_in_flight {
            return;
        }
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
        if Self::host_needs_ssh_password(&host, &engine) {
            self.require_ssh_password(&host, cx);
            return;
        }
        self.refresh_in_flight = true;

        let host_label = host.label.clone();
        let toast_id = format!("host-connect-{}", host.id.as_str());
        let loading_msg = match &host.transport {
            HostTransport::WslDistro { distro_name, .. } => {
                format!("Connecting to WSL2 distro {distro_name}...")
            }
            HostTransport::RemoteSsh {
                user,
                hostname,
                port,
                ..
            } => {
                format!("Connecting to {user}@{hostname}:{port}...")
            }
            _ => format!("Connecting to {host_label}..."),
        };
        let task_title = if has_cached {
            format!("Refreshing {host_label}")
        } else {
            format!("Connecting to {host_label}")
        };

        if !has_cached {
            self.state.update(cx, |s, _| {
                s.host_loading = true;
                s.loading_message = Some(loading_msg.clone());
            });
        }
        if show_progress_toast {
            self.state.update(cx, |s, _| {
                s.start_background_task(toast_id.clone(), task_title, loading_msg.clone());
            });
        }
        cx.notify();

        let host_bg = host.clone();
        let task = cx
            .background_executor()
            .spawn(async move { engine.probe_and_snapshot(&host_bg) });
        cx.spawn(async move |this, cx| {
            let snapshot = task.await;
            let _ = this.update(cx, |app_root, cx| {
                app_root.refresh_in_flight = false;
                app_root.state.update(cx, |s, _| {
                    s.apply_host_snapshot(snapshot.clone());
                });
                app_root.handle_probe_result(&host, &toast_id, show_progress_toast, &snapshot, cx);
                cx.notify();
            });
        })
        .detach();
    }

    pub fn trigger_reconnect_host(&mut self, host_id: HostId, cx: &mut Context<Self>) {
        let (host_opt, engine_opt) = {
            let s = self.state.read(cx);
            (
                s.hosts.iter().find(|h| h.id == host_id).cloned(),
                s.engine.clone(),
            )
        };
        let (Some(host), Some(engine)) = (host_opt, engine_opt) else {
            return;
        };
        self.state.update(cx, |s, _| {
            s.host_menu_open = None;
            s.renaming_host_id = None;
        });
        if Self::host_needs_ssh_password(&host, &engine) {
            self.require_ssh_password(&host, cx);
            return;
        }
        if self.refresh_in_flight {
            self.state.update(cx, |s, _| {
                s.push_notification(
                    NotificationSeverity::Info,
                    "Host operation already in progress",
                    "Wait for the current host operation to finish before reconnecting.",
                );
            });
            cx.notify();
            return;
        }
        self.refresh_in_flight = true;
        let host_label = host.label.clone();
        let toast_id = format!("host-reconnect-{}", host.id.as_str());
        let detail = match &host.transport {
            HostTransport::RemoteSsh {
                user,
                hostname,
                port,
                ..
            } => format!(
                "Closing the cached session and reconnecting to {user}@{hostname}:{port}..."
            ),
            HostTransport::WslDistro { distro_name, .. } => {
                if matches!(host.status, HostStatus::Stopped) {
                    format!("Starting WSL2 distro {distro_name} and connecting...")
                } else {
                    format!("Resetting the connection to WSL2 distro {distro_name}...")
                }
            }
            _ => format!("Re-probing the engine endpoint for {host_label}..."),
        };
        let has_cached = self.state.read(cx).host_snapshots.contains_key(&host.id)
            || !self.state.read(cx).containers.is_empty();
        self.state.update(cx, |s, _| {
            if !has_cached {
                s.host_loading = true;
                s.loading_message = Some(detail.clone());
            }
            s.start_background_task(
                toast_id.clone(),
                format!("Reconnecting to {host_label}"),
                detail,
            );
        });
        cx.notify();

        let host_bg = host.clone();
        let task = cx.background_executor().spawn(async move {
            if let HostTransport::WslDistro { distro_name, .. } = &host_bg.transport
                && matches!(host_bg.status, HostStatus::Stopped)
            {
                engine.start_wsl_distro(distro_name)?;
            }
            engine.reset_host_connection(&host_bg.id);
            Ok::<HostSnapshot, Box<DiagnosticError>>(engine.probe_and_snapshot(&host_bg))
        });
        cx.spawn(async move |this, cx| {
            let res = task.await;
            let _ = this.update(cx, |app_root, cx| {
                app_root.refresh_in_flight = false;
                match res {
                    Ok(snapshot) => {
                        app_root.state.update(cx, |s, _| {
                            s.apply_host_snapshot(snapshot.clone());
                        });
                        app_root.handle_probe_result(&host, &toast_id, true, &snapshot, cx);
                    }
                    Err(diag) => {
                        let detail = diag.raw_message.clone();
                        app_root.state.update(cx, |s, _| {
                            s.host_loading = false;
                            s.loading_message = None;
                            s.finish_background_task_error(
                                &toast_id,
                                format!("Reconnect failed for {host_label}"),
                                detail,
                            );
                        });
                        schedule_toast_dismiss(cx, toast_id, 8);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn trigger_disconnect_host(&mut self, host_id: HostId, cx: &mut Context<Self>) {
        let (host_opt, engine_opt) = {
            let s = self.state.read(cx);
            (
                s.hosts.iter().find(|h| h.id == host_id).cloned(),
                s.engine.clone(),
            )
        };
        let (Some(host), Some(engine)) = (host_opt, engine_opt) else {
            return;
        };
        self.state.update(cx, |s, _| {
            s.host_menu_open = None;
            s.renaming_host_id = None;
        });
        let host_label = host.label.clone();
        let toast_id = format!("host-disconnect-{}", host.id.as_str());
        let detail = match &host.transport {
            HostTransport::WslDistro { distro_name, .. } => {
                format!("Stopping WSL2 distro {distro_name} and verifying machine state...")
            }
            HostTransport::RemoteSsh {
                user,
                hostname,
                port,
                ..
            } => format!("Closing SSH sessions and tunnels to {user}@{hostname}:{port}..."),
            _ => format!("Closing connection to {host_label}..."),
        };
        self.state.update(cx, |s, _| {
            s.start_background_task(
                toast_id.clone(),
                format!("Disconnecting {host_label}"),
                detail,
            );
        });
        cx.notify();

        let host_bg = host.clone();
        let task = cx
            .background_executor()
            .spawn(async move { engine.disconnect_host(&host_bg) });
        cx.spawn(async move |this, cx| {
            let res = task.await;
            let _ = this.update(cx, |app_root, cx| {
                match res {
                    Ok(()) => {
                        app_root.state.update(cx, |s, _| {
                            s.mark_host_disconnected(&host.id);
                            s.finish_background_task_success(
                                &toast_id,
                                format!("Disconnected from {host_label}"),
                                Some("Machine state verified as stopped.".to_string()),
                            );
                        });
                        schedule_toast_dismiss(cx, toast_id, 5);
                    }
                    Err(diag) => {
                        let detail = diag.raw_message.clone();
                        app_root.state.update(cx, |s, _| {
                            s.finish_background_task_error(
                                &toast_id,
                                format!("Failed to disconnect {host_label}"),
                                detail,
                            );
                        });
                        schedule_toast_dismiss(cx, toast_id, 8);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn trigger_wsl_toggle(&mut self, distro: String, start: bool, cx: &mut Context<Self>) {
        let (engine_opt, host_for_stop) = {
            let s = self.state.read(cx);
            let host = s
                .hosts
                .iter()
                .find(|h| {
                    matches!(
                        &h.transport,
                        HostTransport::WslDistro { distro_name, .. } if distro_name == &distro
                    )
                })
                .cloned();
            (s.engine.clone(), host)
        };
        let Some(engine) = engine_opt else {
            return;
        };
        let toast_id = format!("wsl-toggle-{distro}");
        let verb_prog = if start { "Starting" } else { "Stopping" };
        let verb_done = if start { "started" } else { "stopped" };
        self.state.update(cx, |s, _| {
            s.start_background_task(
                toast_id.clone(),
                format!("{verb_prog} WSL2 {distro}"),
                format!("Running wsl.exe for {distro}..."),
            );
            s.status_notice = Some(format!("{verb_prog} WSL2 distro {distro}..."));
        });
        cx.notify();

        let distro_bg = distro.clone();
        let task = cx.background_executor().spawn(async move {
            if start {
                engine.start_wsl_distro(&distro_bg)
            } else if let Some(host) = host_for_stop {
                engine.disconnect_host(&host)
            } else {
                engine.stop_wsl_distro(&distro_bg)
            }
        });
        cx.spawn(async move |this, cx| {
            let res = task.await;
            let _ = this.update(cx, |app_root, cx| {
                match res {
                    Ok(()) => {
                        app_root.state.update(cx, |s, _| {
                            if !start {
                                s.set_wsl_distro_stopped(&distro);
                            }
                            s.status_notice = Some(format!("WSL2 {distro} {verb_done}"));
                            let detail = if start {
                                None
                            } else {
                                Some("Verified stopped with wsl --list --verbose.".to_string())
                            };
                            s.finish_background_task_success(
                                &toast_id,
                                format!("WSL2 {distro} {verb_done}"),
                                detail,
                            );
                        });
                        schedule_toast_dismiss(cx, toast_id, 4);
                        if start {
                            app_root.trigger_host_refresh(cx);
                        }
                    }
                    Err(diag) => {
                        let summary = diag.raw_message.clone();
                        app_root.state.update(cx, |s, _| {
                            s.finish_background_task_error(
                                &toast_id,
                                format!("WSL2 {distro} failed"),
                                summary,
                            );
                            s.active_diagnostic = Some(*diag);
                            s.active_overlay = ActiveOverlay::EngineError;
                        });
                        schedule_toast_dismiss(cx, toast_id, 8);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn trigger_update_check(&mut self, cx: &mut Context<Self>) {
        let Some(engine) = self.state.read(cx).engine.clone() else {
            return;
        };
        let toast_id = "app-update-check".to_string();
        self.state.update(cx, |s, _| {
            s.update_checking = true;
            s.update_check_status = "Checking GitHub releases (ijon6k/podpane)...".to_string();
            s.start_background_task(
                toast_id.clone(),
                "Checking for updates",
                "Fetching latest release from GitHub...".to_string(),
            );
        });
        cx.notify();

        let task = cx
            .background_executor()
            .spawn(async move { engine.check_latest_release() });
        cx.spawn(async move |this, cx| {
            let res = task.await;
            let _ = this.update(cx, |app_root, cx| {
                let is_ok = res.is_ok();
                app_root.state.update(cx, |s, _| {
                    s.apply_update_check_result(res);
                    let msg = s.update_check_status.clone();
                    if is_ok {
                        s.finish_background_task_success(&toast_id, msg, None);
                    } else {
                        s.finish_background_task_error(&toast_id, "Update check failed", msg);
                    }
                });
                schedule_toast_dismiss(cx, toast_id, 5);
                cx.notify();
            });
        })
        .detach();
    }

    fn set_edit_feedback_error(&mut self, message: impl Into<String>, cx: &mut Context<Self>) {
        self.state.update(cx, |s, _| {
            s.ssh_test_feedback = Some(Err(message.into()));
        });
        cx.notify();
    }

    pub fn open_edit_host(
        &mut self,
        host_id: &HostId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(host) = self
            .state
            .read(cx)
            .hosts
            .iter()
            .find(|h| &h.id == host_id)
            .cloned()
        else {
            return;
        };
        let remote_fields = match &host.transport {
            HostTransport::RemoteSsh {
                alias,
                hostname,
                port,
                user,
                identity_file,
                ..
            } => Some((
                alias.clone(),
                hostname.clone(),
                *port,
                user.clone(),
                identity_file.as_ref().map(|p| p.display().to_string()),
            )),
            _ => None,
        };
        let auth_method = match &host.transport {
            HostTransport::RemoteSsh { auth_method, .. } => *auth_method,
            _ => SshAuthMethod::Auto,
        };
        self.state.update(cx, |s, _| {
            s.editing_host_id = Some(host.id.clone());
            s.active_overlay = ActiveOverlay::EditHost;
            s.host_menu_open = None;
            s.renaming_host_id = None;
            s.ssh_testing = false;
            s.ssh_test_feedback = None;
            s.ssh_remember_secret = false;
            if remote_fields.is_some() {
                s.connect_mode = ConnectHostMode::RemoteSsh;
                s.ssh_auth_method = auth_method;
            } else {
                s.connect_mode = ConnectHostMode::WslDistro;
            }
        });
        self.host_rename_input.update(cx, |i, cx| {
            i.set_value(host.label.clone(), window, cx);
        });
        self.ssh_passphrase_input.update(cx, |i, cx| {
            i.set_value("", window, cx);
        });
        self.ssh_password_input.update(cx, |i, cx| {
            i.set_value("", window, cx);
        });
        if let Some((alias, hostname, port, user, key_path)) = remote_fields {
            self.ssh_alias_input.update(cx, |i, cx| {
                i.set_value(alias, window, cx);
            });
            self.ssh_host_input.update(cx, |i, cx| {
                i.set_value(hostname, window, cx);
            });
            self.ssh_port_input.update(cx, |i, cx| {
                i.set_value(port.to_string(), window, cx);
            });
            self.ssh_user_input.update(cx, |i, cx| {
                i.set_value(user, window, cx);
            });
            self.ssh_key_path_input.update(cx, |i, cx| {
                i.set_value(key_path.unwrap_or_default(), window, cx);
            });
        } else {
            self.ssh_alias_input.update(cx, |i, cx| {
                i.set_value("", window, cx);
            });
            self.ssh_host_input.update(cx, |i, cx| {
                i.set_value("", window, cx);
            });
            self.ssh_port_input.update(cx, |i, cx| {
                i.set_value("22", window, cx);
            });
            self.ssh_user_input.update(cx, |i, cx| {
                i.set_value("", window, cx);
            });
            self.ssh_key_path_input.update(cx, |i, cx| {
                i.set_value("", window, cx);
            });
        }
        cx.notify();
    }

    pub fn save_edited_host(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(old_host) = self.state.read(cx).editing_host_id.as_ref().and_then(|id| {
            self.state
                .read(cx)
                .hosts
                .iter()
                .find(|h| &h.id == id)
                .cloned()
        }) else {
            return;
        };
        let label = self.host_rename_input.read(cx).value().trim().to_string();
        if label.is_empty() {
            self.set_edit_feedback_error("Display name is required.", cx);
            return;
        }
        if !old_host.is_remote_ssh() {
            self.clear_ssh_secret_inputs(window, cx);
            self.state.update(cx, |s, _| {
                if let Some(host) = s.hosts.iter_mut().find(|h| h.id == old_host.id) {
                    host.label = label.clone();
                }
                s.sync_saved_ssh_hosts_to_settings();
                s.close_overlay();
                s.editing_host_id = None;
                s.host_menu_open = None;
                s.renaming_host_id = None;
                s.ssh_test_feedback = None;
                s.push_notification(
                    NotificationSeverity::Info,
                    "Host updated",
                    format!("Saved details for {label}"),
                );
            });
            cx.notify();
            return;
        }

        let alias = self.ssh_alias_input.read(cx).value().trim().to_string();
        let hostname = self.ssh_host_input.read(cx).value().trim().to_string();
        let port_raw = self.ssh_port_input.read(cx).value().trim().to_string();
        let user = self.ssh_user_input.read(cx).value().trim().to_string();
        let key_path = self.ssh_key_path_input.read(cx).value().trim().to_string();
        let passphrase = self.ssh_passphrase_input.read(cx).value().to_string();
        let password = self.ssh_password_input.read(cx).value().to_string();
        let auth_method = self.state.read(cx).ssh_auth_method;
        let remember_secret = self.state.read(cx).ssh_remember_secret;
        let engine_opt = self.state.read(cx).engine.clone();

        if hostname.is_empty() {
            self.set_edit_feedback_error("Host / IP is required.", cx);
            return;
        }
        let port = match port_raw.parse::<u16>() {
            Ok(port) if port > 0 => port,
            _ => {
                self.set_edit_feedback_error("Port must be between 1 and 65535.", cx);
                return;
            }
        };
        if auth_method == SshAuthMethod::KeyFile && key_path.is_empty() {
            self.set_edit_feedback_error(
                "Private key path is required for SSH Key authentication.",
                cx,
            );
            return;
        }
        let final_alias = if alias.is_empty() {
            hostname.clone()
        } else {
            alias
        };
        let final_user = if user.is_empty() {
            "root".to_string()
        } else {
            user
        };
        let normalized_identity = (!key_path.is_empty()).then(|| expand_tilde_path(&key_path));
        let HostTransport::RemoteSsh {
            alias: old_alias,
            identity_file: old_identity,
            ..
        } = old_host.transport.clone()
        else {
            return;
        };
        if auth_method == SshAuthMethod::Password
            && password.is_empty()
            && engine_opt
                .as_ref()
                .is_some_and(|engine| !engine.ssh_password_available(&old_host.id, &final_alias))
        {
            self.set_edit_feedback_error(
                "Password is required for Password authentication when no saved password exists.",
                cx,
            );
            return;
        }

        let mut keychain_warning = None;
        if let Some(engine) = &engine_opt {
            let _ = engine.disconnect_host(&old_host);
            if old_alias != final_alias {
                engine.forget_remembered_ssh_password(&old_alias);
            }
            if old_identity.as_deref() != normalized_identity.as_deref()
                && let Some(old_id) = old_identity.as_deref()
            {
                engine.forget_remembered_ssh_passphrase(old_id);
            }
            let old_was_password = matches!(
                &old_host.transport,
                HostTransport::RemoteSsh {
                    auth_method: SshAuthMethod::Password,
                    ..
                }
            );
            if old_was_password && auth_method != SshAuthMethod::Password {
                engine.forget_remembered_ssh_password(&final_alias);
            }
            let creds = if auth_method == SshAuthMethod::Password {
                if password.is_empty() {
                    None
                } else {
                    Some(SshRuntimeCredentials {
                        method: SshAuthMethod::Password,
                        passphrase: None,
                        password: Some(Zeroizing::new(password)),
                    })
                }
            } else {
                Some(SshRuntimeCredentials {
                    method: auth_method,
                    passphrase: (!passphrase.is_empty()).then(|| Zeroizing::new(passphrase)),
                    password: None,
                })
            };
            if let Some(creds) = creds {
                if let Err(err) = engine.set_ssh_credentials(
                    &old_host.id,
                    &final_alias,
                    normalized_identity.as_deref(),
                    creds.clone(),
                    remember_secret,
                ) {
                    if let Err(fallback_err) = engine.set_ssh_credentials(
                        &old_host.id,
                        &final_alias,
                        normalized_identity.as_deref(),
                        creds,
                        false,
                    ) {
                        self.set_edit_feedback_error(
                            format!("Could not update SSH credentials: {fallback_err}"),
                            cx,
                        );
                        return;
                    }
                    keychain_warning = Some(format!(
                        "OS Keychain unavailable ({err}); credential kept in memory for this session only"
                    ));
                }
            } else if auth_method == SshAuthMethod::Password && !remember_secret {
                engine.forget_remembered_ssh_password(&final_alias);
            }
        }

        let is_active = self.state.read(cx).active_host_id.as_ref() == Some(&old_host.id);
        let mut updated = old_host.clone();
        updated.label = label.clone();
        updated.status = if is_active {
            HostStatus::Reconnecting { attempt: 1 }
        } else {
            HostStatus::Stopped
        };
        if let HostTransport::RemoteSsh {
            alias,
            hostname: target_host,
            port: target_port,
            user: target_user,
            auth_method: method,
            identity_file,
            ..
        } = &mut updated.transport
        {
            *alias = final_alias;
            *target_host = hostname;
            *target_port = port;
            *target_user = final_user;
            *method = auth_method;
            *identity_file = normalized_identity;
        }

        self.clear_ssh_secret_inputs(window, cx);
        self.state.update(cx, |s, _| {
            if let Some(host) = s.hosts.iter_mut().find(|h| h.id == updated.id) {
                *host = updated;
            }
            s.sync_saved_ssh_hosts_to_settings();
            s.close_overlay();
            s.editing_host_id = None;
            s.host_menu_open = None;
            s.renaming_host_id = None;
            s.ssh_testing = false;
            s.ssh_test_feedback = None;
            s.push_notification(
                NotificationSeverity::Info,
                "Host updated",
                format!("Saved connection details for {label}"),
            );
            if let Some(warning) = keychain_warning {
                s.push_notification(
                    NotificationSeverity::Warning,
                    "OS Keychain unavailable",
                    warning,
                );
            }
        });
        cx.notify();
        if is_active {
            self.trigger_host_refresh(cx);
        }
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
        let toast_id = format!("enable-podman-{}", host.id.as_str());
        self.state.update(cx, |s, _| {
            s.host_loading = true;
            s.loading_message = Some(format!(
                "Enabling podman.socket on {host_label} (systemctl --user enable --now podman.socket)..."
            ));
            s.start_background_task(
                toast_id.clone(),
                format!("Enabling podman.socket on {host_label}"),
                "systemctl --user enable --now podman.socket".to_string(),
            );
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
                            s.finish_background_task_success(
                                &toast_id,
                                format!("Podman socket enabled on {host_label}"),
                                None,
                            );
                        });
                        schedule_toast_dismiss(cx, toast_id, 4);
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
                            s.finish_background_task_error(
                                &toast_id,
                                format!("Failed to enable podman.socket on {host_label}"),
                                detail,
                            );
                        });
                        schedule_toast_dismiss(cx, toast_id, 8);
                    }
                    Err(err) => {
                        let detail = err.to_string();
                        app_root.state.update(cx, |s, _| {
                            s.status_notice = Some(format!(
                                "Failed to enable podman.socket on {host_label}: {detail}"
                            ));
                            s.finish_background_task_error(
                                &toast_id,
                                format!("Failed to enable podman.socket on {host_label}"),
                                detail,
                            );
                        });
                        schedule_toast_dismiss(cx, toast_id, 8);
                    }
                }
                app_root.trigger_host_refresh(cx);
            });
        })
        .detach();
    }

    pub fn trigger_ssh_test(&mut self, cx: &mut Context<Self>) {
        let alias = self.ssh_alias_input.read(cx).value().trim().to_string();
        let hostname = self.ssh_host_input.read(cx).value().trim().to_string();
        let port = self
            .ssh_port_input
            .read(cx)
            .value()
            .trim()
            .parse::<u16>()
            .unwrap_or(22);
        let user = self.ssh_user_input.read(cx).value().trim().to_string();
        let key_path = self.ssh_key_path_input.read(cx).value().trim().to_string();
        let passphrase = self.ssh_passphrase_input.read(cx).value().to_string();
        let password = self.ssh_password_input.read(cx).value().to_string();
        let auth_method = self.state.read(cx).ssh_auth_method;

        if hostname.is_empty() {
            self.state.update(cx, |s, _| {
                s.ssh_test_feedback = Some(Err("Target Host / IP is required.".to_string()));
            });
            cx.notify();
            return;
        }
        let final_alias = if alias.is_empty() {
            hostname.clone()
        } else {
            alias
        };
        let final_user = if user.is_empty() {
            "root".to_string()
        } else {
            user
        };
        let identity_file = (!key_path.is_empty()).then(|| PathBuf::from(key_path));
        let profile = crate::state::AppState::build_temp_ssh_profile(
            final_alias,
            hostname,
            port,
            final_user,
            auth_method,
            identity_file,
        );
        let creds = SshRuntimeCredentials {
            method: auth_method,
            passphrase: (!passphrase.is_empty()).then(|| Zeroizing::new(passphrase)),
            password: (!password.is_empty()).then(|| Zeroizing::new(password)),
        };

        let Some(engine) = self.state.read(cx).engine.clone() else {
            self.state.update(cx, |s, _| {
                s.ssh_test_feedback = Some(Err("Engine manager unavailable".to_string()));
            });
            cx.notify();
            return;
        };

        self.state.update(cx, |s, _| {
            s.ssh_testing = true;
            s.ssh_test_feedback = None;
        });
        cx.notify();

        let profile_bg = profile.clone();
        let task = cx
            .background_executor()
            .spawn(async move { engine.test_ssh_connection_with_creds(&profile_bg, creds) });
        cx.spawn(async move |this, cx| {
            let res = task.await;
            let _ = this.update(cx, |app_root, cx| {
                app_root.state.update(cx, |s, _| {
                    s.apply_ssh_test_result(&profile, res);
                });
                cx.notify();
            });
        })
        .detach();
    }

    pub fn trigger_unlock_ssh_host(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let password = self.ssh_password_input.read(cx).value().to_string();
        if password.is_empty() {
            self.state.update(cx, |s, _| {
                s.status_notice = Some("SSH password cannot be empty".to_string());
            });
            cx.notify();
            return;
        }
        let (host_opt, engine_opt, remember) = {
            let s = self.state.read(cx);
            let target = s
                .ssh_password_prompt_host_id
                .as_ref()
                .and_then(|id| s.hosts.iter().find(|h| &h.id == id))
                .or_else(|| s.active_host())
                .cloned();
            (target, s.engine.clone(), s.ssh_password_prompt_remember)
        };
        let (Some(host), Some(engine)) = (host_opt, engine_opt) else {
            return;
        };
        if let HostTransport::RemoteSsh {
            alias,
            identity_file,
            ..
        } = &host.transport
        {
            let creds = SshRuntimeCredentials {
                method: SshAuthMethod::Password,
                passphrase: None,
                password: Some(Zeroizing::new(password)),
            };
            if let Err(err) = engine.set_ssh_credentials(
                &host.id,
                alias,
                identity_file.as_deref(),
                creds.clone(),
                remember,
            ) {
                let _ = engine.set_ssh_credentials(
                    &host.id,
                    alias,
                    identity_file.as_deref(),
                    creds,
                    false,
                );
                self.state.update(cx, |s, _| {
                    s.push_notification(
                        NotificationSeverity::Warning,
                        "OS Keychain unavailable",
                        err.to_string(),
                    );
                });
            }
        }
        self.clear_ssh_secret_inputs(window, cx);
        self.state.update(cx, |s, _| {
            s.ssh_password_prompt_host_id = None;
            s.close_overlay();
        });
        self.trigger_host_refresh(cx);
    }
}
