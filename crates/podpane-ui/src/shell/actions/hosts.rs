use std::path::PathBuf;

use gpui_kit::{Context, Window};
use podpane_core::model::{HostStatus, HostTransport, SshAuthMethod};
use podpane_engine::SshRuntimeCredentials;
use zeroize::Zeroizing;

use crate::shell::AppRoot;
use crate::shell::actions::schedule_toast_dismiss;
use crate::state::{ActiveOverlay, NotificationSeverity};

impl AppRoot {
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

        if !has_cached {
            self.state.update(cx, |s, _| {
                s.host_loading = true;
                s.loading_message = Some(loading_msg.clone());
            });
        }
        if show_progress_toast && !has_cached {
            self.state.update(cx, |s, _| {
                s.start_background_task(
                    toast_id.clone(),
                    format!("Connecting to {host_label}"),
                    loading_msg.clone(),
                );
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
                let final_status = snapshot.status.clone();
                app_root.state.update(cx, |s, _| {
                    s.apply_host_snapshot(snapshot);
                    s.tasks.retain(|t| t.id != toast_id);
                });

                if show_progress_toast && !has_cached {
                    match final_status {
                        HostStatus::Connected { .. } => {
                            app_root.state.update(cx, |s, _| {
                                s.finish_background_task_success(
                                    &toast_id,
                                    format!("Connected to {host_label}"),
                                    host.runtime_version.clone(),
                                );
                            });
                            schedule_toast_dismiss(cx, toast_id, 4);
                        }
                        HostStatus::SocketInactive => {
                            app_root.state.update(cx, |s, _| {
                                s.finish_background_task_error(
                                    &toast_id,
                                    format!("Socket inactive on {host_label}"),
                                    "Start or enable the container socket on this host."
                                        .to_string(),
                                );
                            });
                            schedule_toast_dismiss(cx, toast_id, 7);
                        }
                        HostStatus::Error(ref diag) => {
                            let raw_lower = diag.raw_message.to_ascii_lowercase();
                            let needs_ssh_prompt = host.is_remote_ssh()
                                && (diag.code == "AUTH_FAILED"
                                    || raw_lower.contains("password")
                                    || raw_lower.contains("auth"));
                            if needs_ssh_prompt {
                                app_root.state.update(cx, |s, _| {
                                    s.dismiss_toast(&toast_id);
                                    s.ssh_password_prompt_host_id = Some(host.id.clone());
                                    s.active_overlay = ActiveOverlay::SshPasswordPrompt;
                                });
                            } else {
                                app_root.state.update(cx, |s, _| {
                                    s.finish_background_task_error(
                                        &toast_id,
                                        format!("Failed to connect to {host_label}"),
                                        diag.raw_message.clone(),
                                    );
                                });
                                schedule_toast_dismiss(cx, toast_id, 8);
                            }
                        }
                        HostStatus::Stopped | HostStatus::Reconnecting { .. } => {
                            app_root.state.update(cx, |s, _| {
                                s.dismiss_toast(&toast_id);
                            });
                        }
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
                            s.status_notice = Some(format!("WSL2 {distro} {verb_done}"));
                            s.finish_background_task_success(
                                &toast_id,
                                format!("WSL2 {distro} {verb_done}"),
                                None,
                            );
                        });
                        schedule_toast_dismiss(cx, toast_id, 4);
                        app_root.trigger_host_refresh(cx);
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
