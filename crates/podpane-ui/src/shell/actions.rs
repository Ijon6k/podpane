use std::time::Duration;

use gpui_kit::{Context, Window};
use podpane_core::model::{ContainerId, HostStatus, ImageId, SshAuthMethod};
use podpane_core::safety::WriteLockGuard;
use podpane_engine::{
    ComposeAction, EngineError, SessionKey, SessionKind, SshRuntimeCredentials, TerminalLaunchSpec,
    build_compose_command, build_git_clone_command, build_git_pull_rebuild_command,
    collect_importable_local_stack_files, posix_join, validate_stack_file_name,
};
use zeroize::Zeroizing;

use crate::shell::{AppRoot, ContainerBulkAction, terminal_view};
use crate::state::{
    ActiveOverlay, AppRoute, AppState, BackgroundTask, ConfirmActionKind, DrawerSessionKind,
    NotificationSeverity, StackSourceKind, strip_ansi_codes,
};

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
                            app_root.trigger_host_refresh(cx);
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
                app_root.refresh_in_flight = false;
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
                            s.push_notification(
                                NotificationSeverity::Error,
                                "Container action failed",
                                err.to_string(),
                            );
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

    pub fn sync_stack_editor_from_state(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let next_content = self
            .state
            .read(cx)
            .active_stack_file()
            .filter(|f| !f.is_blocked())
            .map(|f| f.content.clone())
            .unwrap_or_default();
        self.stack_editor_textarea.update(cx, |ta, cx| {
            ta.set_value(next_content, window, cx);
        });
    }

    pub fn open_new_compose_stack_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.state.update(cx, |s, _| {
            s.new_stack_error = None;
            s.host_browser_pick_parent_for_new_stack = false;
            s.active_overlay = ActiveOverlay::NewComposeStack;
        });
        self.new_stack_name_input.update(cx, |i, cx| {
            if i.value().trim().is_empty() {
                i.set_value("web-stack", window, cx);
            }
            i.focus(window, cx);
        });
        cx.notify();
    }

    pub fn open_compose_stack_by_name(
        &mut self,
        stack_name: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let dir_to_load = self.state.update(cx, |s, _| {
            s.navigate(AppRoute::Deploy);
            s.deploy_sub_tab = crate::state::DeploySubTab::Compose;
            if let Some(folder) = s.stack_folders.iter().find(|f| f.name == stack_name) {
                if folder.files.is_empty() && !folder.directory.is_empty() {
                    Some(folder.directory.clone())
                } else {
                    s.select_stack_folder_in_ui(stack_name);
                    None
                }
            } else {
                None
            }
        });
        if let Some(dir) = dir_to_load {
            self.trigger_open_host_stack(dir, window, cx);
        } else {
            self.sync_stack_editor_from_state(window, cx);
            cx.notify();
        }
    }

    pub fn trigger_browse_host_dir(
        &mut self,
        dir_path: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (host_opt, engine_opt) = {
            let s = self.state.read(cx);
            (s.active_host().cloned(), s.engine.clone())
        };
        let (Some(host), Some(engine)) = (host_opt, engine_opt) else {
            self.state.update(cx, |s, _| {
                s.host_browser_error = Some("No active host engine selected.".to_string());
                s.active_overlay = ActiveOverlay::BrowseHostFolder;
            });
            cx.notify();
            return;
        };
        if let Some(ref target) = dir_path {
            self.host_browser_path_input.update(cx, |i, cx| {
                i.set_value(target.clone(), window, cx);
            });
        }
        self.state.update(cx, |s, _| {
            s.host_browser_loading = true;
            s.host_browser_error = None;
            s.host_browser_mkdir_open = false;
            s.active_overlay = ActiveOverlay::BrowseHostFolder;
        });
        cx.notify();

        let task = cx
            .background_executor()
            .spawn(async move { engine.browse_host_directory(&host, dir_path.as_deref()) });
        cx.spawn_in(window, async move |this, cx| {
            let res = task.await;
            let _ = this.update_in(cx, |app_root, window, cx| {
                match res {
                    Ok(listing) => {
                        let cwd = listing.current_path.clone();
                        app_root.host_browser_path_input.update(cx, |i, cx| {
                            i.set_value(cwd, window, cx);
                        });
                        app_root.state.update(cx, |s, _| {
                            s.host_browser_loading = false;
                            s.host_browser_error = None;
                            s.host_browser_listing = Some(listing);
                        });
                    }
                    Err(err) => {
                        app_root.state.update(cx, |s, _| {
                            s.host_browser_loading = false;
                            s.host_browser_error = Some(err.to_string());
                        });
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn trigger_mkdir_in_browser(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let folder_name = self
            .host_browser_mkdir_input
            .read(cx)
            .value()
            .trim()
            .to_string();
        let (host_opt, engine_opt, parent_dir, mode) = {
            let s = self.state.read(cx);
            let parent = s
                .host_browser_listing
                .as_ref()
                .map_or_else(|| "~".to_string(), |l| l.current_path.clone());
            (
                s.active_host().cloned(),
                s.engine.clone(),
                parent,
                s.write_lock,
            )
        };
        let (Some(host), Some(engine)) = (host_opt, engine_opt) else {
            return;
        };
        let guard = WriteLockGuard::new(mode);
        let task = cx
            .background_executor()
            .spawn(async move { engine.mkdir_on_host(&host, guard, &parent_dir, &folder_name) });
        cx.spawn_in(window, async move |this, cx| {
            let res = task.await;
            let _ = this.update_in(cx, |app_root, window, cx| match res {
                Ok(created_path) => {
                    app_root.state.update(cx, |s, _| {
                        s.host_browser_mkdir_open = false;
                        s.host_browser_error = None;
                    });
                    app_root.trigger_browse_host_dir(Some(created_path), window, cx);
                }
                Err(EngineError::WriteLocked { .. }) => {
                    app_root.state.update(cx, |s, _| {
                        s.host_browser_pick_parent_for_new_stack = false;
                        s.active_overlay = ActiveOverlay::SafeModeUnlock;
                    });
                    cx.notify();
                }
                Err(err) => {
                    app_root.state.update(cx, |s, _| {
                        s.host_browser_error = Some(err.to_string());
                    });
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub fn trigger_open_host_stack(
        &mut self,
        dir_path: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (host_opt, engine_opt) = {
            let s = self.state.read(cx);
            (s.active_host().cloned(), s.engine.clone())
        };
        let (Some(host), Some(engine)) = (host_opt, engine_opt) else {
            return;
        };
        let source_kind = if host.is_remote_ssh() {
            StackSourceKind::RemoteSsh
        } else {
            StackSourceKind::LocalFolder
        };
        self.state.update(cx, |s, _| {
            s.host_browser_loading = false;
            s.close_overlay();
            s.compose_busy_message = Some(format!("Loading {dir_path}..."));
        });
        cx.notify();

        let dir_for_task = dir_path.clone();
        let task = cx
            .background_executor()
            .spawn(async move { engine.load_host_stack_workspace(&host, &dir_for_task) });
        cx.spawn_in(window, async move |this, cx| {
            let res = task.await;
            let _ = this.update_in(cx, |app_root, window, cx| {
                match res {
                    Ok(ws) => {
                        app_root.state.update(cx, |s, _| {
                            s.apply_host_stack_workspace(ws, source_kind);
                            s.status_notice = Some(format!("Opened stack workspace {dir_path}"));
                        });
                        app_root.sync_stack_editor_from_state(window, cx);
                    }
                    Err(err) => {
                        app_root.state.update(cx, |s, _| {
                            s.compose_busy_message = None;
                            s.status_notice = Some(format!("Failed opening {dir_path}: {err}"));
                        });
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn trigger_create_new_stack(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = self
            .new_stack_name_input
            .read(cx)
            .value()
            .trim()
            .to_string();
        let parent = self
            .new_stack_parent_input
            .read(cx)
            .value()
            .trim()
            .to_string();
        if name.is_empty()
            || name.contains('/')
            || name.contains('\\')
            || name == "."
            || name == ".."
        {
            self.state.update(cx, |s, _| {
                s.new_stack_error =
                    Some("Enter a valid folder name (without slashes or '..').".to_string());
            });
            cx.notify();
            return;
        }
        let parent_clean = if parent.is_empty() {
            "~/stacks".to_string()
        } else {
            parent
        };
        let target_dir = posix_join(&parent_clean, &name);

        let (host_opt, engine_opt, template, mode) = {
            let s = self.state.read(cx);
            (
                s.active_host().cloned(),
                s.engine.clone(),
                s.new_stack_template,
                s.write_lock,
            )
        };
        let files = template.scaffold_files(&name);

        let (Some(host), Some(engine)) = (host_opt, engine_opt) else {
            self.state.update(cx, |s, _| {
                s.new_stack_error = Some("No active host engine selected.".to_string());
            });
            cx.notify();
            return;
        };
        let source_kind = if host.is_remote_ssh() {
            StackSourceKind::RemoteSsh
        } else {
            StackSourceKind::LocalFolder
        };
        let guard = WriteLockGuard::new(mode);

        self.state.update(cx, |s, _| {
            s.new_stack_error = None;
            s.compose_busy_message = Some(format!("Creating {target_dir}..."));
        });
        cx.notify();

        let dir_for_msg = target_dir.clone();
        let task = cx.background_executor().spawn(async move {
            engine.create_host_stack_directory(&host, guard, &target_dir, &files)
        });
        cx.spawn_in(window, async move |this, cx| {
            let res = task.await;
            let _ = this.update_in(cx, |app_root, window, cx| {
                match res {
                    Ok(ws) => {
                        app_root.state.update(cx, |s, _| {
                            s.close_overlay();
                            s.apply_host_stack_workspace(ws, source_kind);
                            s.status_notice =
                                Some(format!("Created Compose stack at {dir_for_msg}"));
                        });
                        app_root.sync_stack_editor_from_state(window, cx);
                    }
                    Err(EngineError::WriteLocked { .. }) => {
                        app_root.state.update(cx, |s, _| {
                            s.compose_busy_message = None;
                            s.active_overlay = ActiveOverlay::SafeModeUnlock;
                        });
                    }
                    Err(err) => {
                        app_root.state.update(cx, |s, _| {
                            s.compose_busy_message = None;
                            s.new_stack_error = Some(err.to_string());
                        });
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn trigger_import_local_folder_to_host(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let rx = cx.prompt_for_paths(gpui_kit::PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Select Local Folder Containing compose.yml & .env".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = rx.await else {
                return;
            };
            let Some(local_dir) = paths.into_iter().next() else {
                return;
            };

            let info = this.update(cx, |app_root, cx| {
                let s = app_root.state.read(cx);
                (s.active_host().cloned(), s.engine.clone(), s.write_lock)
            });
            let Ok((host_opt, engine_opt, mode)) = info else {
                return;
            };

            let is_local_native = host_opt.as_ref().is_none_or(|h| {
                matches!(
                    h.transport,
                    podpane_core::model::HostTransport::LocalUnixSocket { .. }
                        | podpane_core::model::HostTransport::WindowsNamedPipe { .. }
                )
            });

            if is_local_native {
                let _ = this.update_in(cx, |app_root, window, cx| {
                    app_root.state.update(cx, |s, _| {
                        s.add_local_stack_folder(local_dir);
                    });
                    app_root.sync_stack_editor_from_state(window, cx);
                    cx.notify();
                });
                return;
            }

            let (Some(host), Some(engine)) = (host_opt, engine_opt) else {
                return;
            };
            let folder_name = local_dir
                .file_name()
                .and_then(|n| n.to_str())
                .filter(|n| !n.is_empty())
                .unwrap_or("imported-stack")
                .to_string();
            let remote_dir = format!("~/stacks/{folder_name}");
            let source_kind = if host.is_remote_ssh() {
                StackSourceKind::RemoteSsh
            } else {
                StackSourceKind::LocalFolder
            };
            let guard = WriteLockGuard::new(mode);

            let _ = this.update(cx, |app_root, cx| {
                app_root.state.update(cx, |s, _| {
                    s.compose_busy_message =
                        Some(format!("Syncing guardrail-safe files to {remote_dir}..."));
                });
                cx.notify();
            });

            let dir_for_task = remote_dir.clone();
            let res = cx
                .background_executor()
                .spawn(async move {
                    let files = collect_importable_local_stack_files(&local_dir)?;
                    if files.is_empty() {
                        return Err(EngineError::InvalidInput(
                            "No guardrail-allowed text files (<= 256 KB) found in selected folder."
                                .to_string(),
                        ));
                    }
                    engine.create_host_stack_directory(&host, guard, &dir_for_task, &files)
                })
                .await;

            let _ = this.update_in(cx, |app_root, window, cx| {
                match res {
                    Ok(ws) => {
                        app_root.state.update(cx, |s, _| {
                            s.apply_host_stack_workspace(ws, source_kind);
                            s.status_notice = Some(format!("Imported local stack to {remote_dir}"));
                        });
                        app_root.sync_stack_editor_from_state(window, cx);
                    }
                    Err(EngineError::WriteLocked { .. }) => {
                        app_root.state.update(cx, |s, _| {
                            s.compose_busy_message = None;
                            s.active_overlay = ActiveOverlay::SafeModeUnlock;
                        });
                    }
                    Err(err) => {
                        app_root.state.update(cx, |s, _| {
                            s.compose_busy_message = None;
                            s.status_notice = Some(format!("Import failed: {err}"));
                        });
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn trigger_save_stack_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let editor_content = self.stack_editor_textarea.read(cx).value().to_string();
        let (host_opt, engine_opt, folder_dir, file_name, mode) = {
            let s = self.state.read(cx);
            let folder_dir = s
                .selected_stack_folder
                .as_ref()
                .and_then(|name| s.stack_folders.iter().find(|f| &f.name == name))
                .map(|f| f.directory.clone());
            let file_name = s.selected_stack_file.clone();
            (
                s.active_host().cloned(),
                s.engine.clone(),
                folder_dir,
                file_name,
                s.write_lock,
            )
        };
        let (Some(dir), Some(fname)) = (folder_dir, file_name) else {
            return;
        };
        let guard = WriteLockGuard::new(mode);

        let (Some(host), Some(engine)) = (host_opt, engine_opt) else {
            self.state.update(cx, |s, _| {
                s.save_selected_stack_file(editor_content);
            });
            cx.notify();
            return;
        };

        let fname_for_task = fname.clone();
        let dir_for_task = dir.clone();
        let content_for_task = editor_content.clone();
        let task = cx.background_executor().spawn(async move {
            engine.write_host_stack_file(
                &host,
                guard,
                &dir_for_task,
                &fname_for_task,
                &content_for_task,
            )
        });
        cx.spawn_in(window, async move |this, cx| {
            let res = task.await;
            let _ = this.update_in(cx, |app_root, _window, cx| {
                match res {
                    Ok(()) => {
                        app_root.state.update(cx, |s, _| {
                            s.save_selected_stack_file(editor_content);
                            s.status_notice = Some(format!("Saved {fname} to {dir}"));
                        });
                    }
                    Err(EngineError::WriteLocked { .. }) => {
                        app_root.state.update(cx, |s, _| {
                            s.active_overlay = ActiveOverlay::SafeModeUnlock;
                        });
                    }
                    Err(err) => {
                        app_root.state.update(cx, |s, _| {
                            s.status_notice = Some(format!("Failed saving {fname}: {err}"));
                        });
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn trigger_create_stack_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let raw_name = self
            .compose_new_file_input
            .read(cx)
            .value()
            .trim()
            .to_string();
        let valid_name = match validate_stack_file_name(&raw_name) {
            Ok(n) => n,
            Err(err) => {
                self.state.update(cx, |s, _| {
                    s.status_notice = Some(err.to_string());
                });
                cx.notify();
                return;
            }
        };

        let initial_content = match valid_name.to_ascii_lowercase().as_str() {
            ".env" => "# Stack environment variables\n".to_string(),
            "compose.yml" | "compose.yaml" => {
                "services:\n  app:\n    image: alpine:3.20\n".to_string()
            }
            "readme.md" => "# Stack Notes\n\nDocument ports and env variables here.\n".to_string(),
            _ => String::new(),
        };

        let (host_opt, engine_opt, stack_name, dir, mode) = {
            let s = self.state.read(cx);
            let folder = s
                .selected_stack_folder
                .as_ref()
                .and_then(|name| s.stack_folders.iter().find(|f| &f.name == name));
            (
                s.active_host().cloned(),
                s.engine.clone(),
                folder.map(|f| f.name.clone()),
                folder.map(|f| f.directory.clone()),
                s.write_lock,
            )
        };
        let (Some(stack_name), Some(dir)) = (stack_name, dir) else {
            return;
        };
        let (Some(host), Some(engine)) = (host_opt, engine_opt) else {
            return;
        };
        let guard = WriteLockGuard::new(mode);
        let content_for_task = initial_content.clone();
        let name_for_task = valid_name.clone();
        let dir_for_task = dir;

        let task = cx.background_executor().spawn(async move {
            engine.write_host_stack_file(
                &host,
                guard,
                &dir_for_task,
                &name_for_task,
                &content_for_task,
            )
        });
        cx.spawn_in(window, async move |this, cx| {
            let res = task.await;
            let _ = this.update_in(cx, |app_root, window, cx| {
                match res {
                    Ok(()) => {
                        app_root.state.update(cx, |s, _| {
                            if let Some(folder) =
                                s.stack_folders.iter_mut().find(|f| f.name == stack_name)
                            {
                                folder.files.retain(|f| f.path != valid_name);
                                folder.files.push(crate::state::StackFileItem {
                                    path: valid_name.clone(),
                                    size_bytes: initial_content.len(),
                                    content: initial_content,
                                    is_binary: false,
                                    modified: false,
                                });
                            }
                            s.compose_new_file_open = false;
                            s.open_stack_file_tab(&valid_name);
                            s.status_notice = Some(format!("Created {valid_name}"));
                        });
                        app_root.sync_stack_editor_from_state(window, cx);
                    }
                    Err(EngineError::WriteLocked { .. }) => {
                        app_root.state.update(cx, |s, _| {
                            s.active_overlay = ActiveOverlay::SafeModeUnlock;
                        });
                    }
                    Err(err) => {
                        app_root.state.update(cx, |s, _| {
                            s.status_notice = Some(format!("Create file failed: {err}"));
                        });
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn trigger_compose_action(&mut self, action: ComposeAction, cx: &mut Context<Self>) {
        let (host_opt, engine_opt, stack_name, dir_opt, mode, alias, runtime) = {
            let s = self.state.read(cx);
            let stack_name = s.selected_stack_folder.clone();
            let dir_opt = stack_name
                .as_ref()
                .and_then(|n| s.stack_folders.iter().find(|f| &f.name == n))
                .map(|f| f.directory.clone());
            let (alias, rt) = s.active_host().map_or_else(
                || {
                    (
                        "local".to_string(),
                        podpane_core::model::RuntimeKind::Docker,
                    )
                },
                |h| (h.label.clone(), h.runtime),
            );
            (
                s.active_host().cloned(),
                s.engine.clone(),
                stack_name,
                dir_opt,
                s.write_lock,
                alias,
                rt,
            )
        };
        let (Some(stack_name), Some(dir)) = (stack_name, dir_opt) else {
            return;
        };
        let guard = WriteLockGuard::new(mode);
        let cmd = match build_compose_command(guard, &alias, runtime, &dir, &stack_name, action) {
            Ok(c) => c,
            Err(EngineError::WriteLocked { .. }) => {
                self.state.update(cx, |s, _| {
                    s.active_overlay = ActiveOverlay::SafeModeUnlock;
                });
                cx.notify();
                return;
            }
            Err(err) => {
                self.state.update(cx, |s, _| {
                    s.status_notice = Some(err.to_string());
                });
                cx.notify();
                return;
            }
        };

        let (Some(host), Some(engine)) = (host_opt, engine_opt) else {
            return;
        };
        let task_id = format!("compose-{stack_name}");
        self.state.update(cx, |s, _| {
            s.compose_busy_message = Some(format!("Running {cmd}..."));
            s.tasks.retain(|t| t.id != task_id);
            s.tasks.push(BackgroundTask {
                id: task_id.clone(),
                title: format!("Compose · {stack_name}"),
                detail: cmd.clone(),
                progress: 0.45,
            });
            if let Some(host_ref) = s.active_host().cloned() {
                let key = SessionKey::new(host_ref.id, SessionKind::HostShell, "deploy");
                s.open_session(key.clone(), "Compose Deploy");
                s.push_session_line(&key, format!("$ {cmd}"));
                s.push_session_line(
                    &key,
                    "# running compose command (image pulls may take up to 5 minutes)...",
                );
            }
        });
        cx.notify();

        let cmd_for_task = cmd.clone();
        let task = cx
            .background_executor()
            .spawn(async move { engine.exec_host_command_with_timeout(&host, &cmd_for_task, 300) });
        cx.spawn(async move |this, cx| {
            let res = task.await;
            let _ = this.update(cx, |app_root, cx| {
                app_root.state.update(cx, |s, _| {
                    s.compose_busy_message = None;
                    s.tasks.retain(|t| t.id != task_id);
                    if let Some(host_ref) = s.active_host().cloned() {
                        let key = SessionKey::new(host_ref.id, SessionKind::HostShell, "deploy");
                        s.open_session(key.clone(), "Compose Deploy");
                        match &res {
                            Ok(out) => {
                                for line in out.stdout.lines() {
                                    let clean = strip_ansi_codes(line);
                                    if !clean.is_empty() {
                                        s.push_session_line(&key, clean);
                                    }
                                }
                                for line in out.stderr.lines() {
                                    let clean = strip_ansi_codes(line);
                                    if !clean.is_empty() {
                                        s.push_session_line(&key, format!("[stderr] {clean}"));
                                    }
                                }
                                if out.exit_code != 0
                                    && out.stderr.contains("found unknown escape character")
                                {
                                    s.push_session_line(
                                        &key,
                                        "# hint: In YAML double-quoted strings, write \"${VAR}\" instead of \"\\${VAR}\".",
                                    );
                                }
                            }
                            Err(err) => {
                                s.push_session_line(&key, format!("[error] {err}"));
                            }
                        }
                    }
                    match res {
                        Ok(out) if out.exit_code == 0 => {
                            if let Some(target) =
                                s.stack_folders.iter_mut().find(|f| f.name == stack_name)
                            {
                                match action {
                                    ComposeAction::Up | ComposeAction::Restart => {
                                        target.running = true;
                                    }
                                    ComposeAction::Down => target.running = false,
                                    _ => {}
                                }
                            }
                            s.push_notification(
                                NotificationSeverity::Info,
                                format!("Compose completed ({stack_name})"),
                                cmd.clone(),
                            );
                        }
                        Ok(out) => {
                            let clean_err = strip_ansi_codes(out.stderr.trim());
                            let summary = clean_err
                                .lines()
                                .last()
                                .unwrap_or(&clean_err)
                                .to_string();
                            s.push_notification(
                                NotificationSeverity::Error,
                                format!("Compose failed (exit {})", out.exit_code),
                                summary,
                            );
                        }
                        Err(err) => {
                            s.push_notification(
                                NotificationSeverity::Error,
                                "Compose error",
                                err.to_string(),
                            );
                        }
                    }
                });
                app_root.trigger_host_refresh(cx);
                cx.notify();
            });
        })
        .detach();
    }

    pub fn trigger_clone_git_stack(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let url = self.git_url_input.read(cx).value().trim().to_string();
        let branch = self.git_branch_input.read(cx).value().trim().to_string();
        let target = self
            .git_target_dir_input
            .read(cx)
            .value()
            .trim()
            .to_string();
        let final_url = if url.is_empty() {
            "https://github.com/podpane/example-stack.git".to_string()
        } else {
            url
        };
        let final_target = if target.is_empty() {
            "~/stacks/cloned-stack".to_string()
        } else {
            target
        };
        let branch_opt = (!branch.is_empty()).then_some(branch);

        let (host_opt, engine_opt, mode, is_connected) = {
            let s = self.state.read(cx);
            let h = s.active_host().cloned();
            let conn = h
                .as_ref()
                .is_some_and(|hp| matches!(hp.status, HostStatus::Connected { .. }));
            (h, s.engine.clone(), s.write_lock, conn)
        };

        if !is_connected || host_opt.is_none() || engine_opt.is_none() {
            self.state.update(cx, |s, _| {
                s.clone_git_stack(&final_url, branch_opt.as_deref(), &final_target);
            });
            self.sync_stack_editor_from_state(window, cx);
            cx.notify();
            return;
        }

        let (Some(host), Some(engine)) = (host_opt, engine_opt) else {
            return;
        };
        let guard = WriteLockGuard::new(mode);
        let cmd = match build_git_clone_command(
            guard,
            &host.label,
            &final_url,
            branch_opt.as_deref(),
            &final_target,
        ) {
            Ok(c) => c,
            Err(EngineError::WriteLocked { .. }) => {
                self.state.update(cx, |s, _| {
                    s.active_overlay = ActiveOverlay::SafeModeUnlock;
                });
                cx.notify();
                return;
            }
            Err(err) => {
                self.state.update(cx, |s, _| {
                    s.status_notice = Some(err.to_string());
                });
                cx.notify();
                return;
            }
        };

        let source_kind = StackSourceKind::GitRepo;
        self.state.update(cx, |s, _| {
            s.close_overlay();
            s.compose_busy_message = Some(format!("Cloning {final_url}..."));
        });
        cx.notify();

        let task = cx.background_executor().spawn(async move {
            let out = engine.exec_host_command_with_timeout(&host, &cmd, 300)?;
            if out.exit_code != 0 {
                return Err(EngineError::Transport(format!(
                    "git clone exited with code {}: {}",
                    out.exit_code,
                    strip_ansi_codes(out.stderr.trim())
                )));
            }
            engine.load_host_stack_workspace(&host, &final_target)
        });
        cx.spawn_in(window, async move |this, cx| {
            let res = task.await;
            let _ = this.update_in(cx, |app_root, window, cx| {
                match res {
                    Ok(ws) => {
                        app_root.state.update(cx, |s, _| {
                            s.apply_host_stack_workspace(ws, source_kind);
                            s.push_notification(
                                NotificationSeverity::Info,
                                "Git repository cloned",
                                final_url.clone(),
                            );
                        });
                        app_root.sync_stack_editor_from_state(window, cx);
                    }
                    Err(err) => {
                        app_root.state.update(cx, |s, _| {
                            s.compose_busy_message = None;
                            s.push_notification(
                                NotificationSeverity::Error,
                                "Git clone failed",
                                err.to_string(),
                            );
                        });
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn trigger_pull_rebuild_stack(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (host_opt, engine_opt, stack_name, dir_opt, branch_opt, mode) = {
            let s = self.state.read(cx);
            let folder = s
                .selected_stack_folder
                .as_ref()
                .and_then(|n| s.stack_folders.iter().find(|f| &f.name == n));
            (
                s.active_host().cloned(),
                s.engine.clone(),
                folder.map(|f| f.name.clone()),
                folder.map(|f| f.directory.clone()),
                folder.and_then(|f| f.branch.clone()),
                s.write_lock,
            )
        };
        let (Some(host), Some(engine), Some(stack_name), Some(dir)) =
            (host_opt, engine_opt, stack_name, dir_opt)
        else {
            return;
        };
        let guard = WriteLockGuard::new(mode);
        let cmd = match build_git_pull_rebuild_command(
            guard,
            &host.label,
            host.runtime,
            &dir,
            branch_opt.as_deref(),
            &stack_name,
        ) {
            Ok(c) => c,
            Err(EngineError::WriteLocked { .. }) => {
                self.state.update(cx, |s, _| {
                    s.active_overlay = ActiveOverlay::SafeModeUnlock;
                });
                cx.notify();
                return;
            }
            Err(err) => {
                self.state.update(cx, |s, _| {
                    s.status_notice = Some(err.to_string());
                });
                cx.notify();
                return;
            }
        };

        self.state.update(cx, |s, _| {
            s.compose_busy_message = Some(format!("Running Git Pull & Rebuild on {stack_name}..."));
        });
        cx.notify();

        let dir_for_reload = dir;
        let task = cx.background_executor().spawn(async move {
            let out = engine.exec_host_command_with_timeout(&host, &cmd, 300)?;
            if out.exit_code != 0 {
                return Err(EngineError::Transport(format!(
                    "Pull & rebuild exited with code {}: {}",
                    out.exit_code,
                    strip_ansi_codes(out.stderr.trim())
                )));
            }
            engine.load_host_stack_workspace(&host, &dir_for_reload)
        });
        cx.spawn_in(window, async move |this, cx| {
            let res = task.await;
            let _ = this.update_in(cx, |app_root, window, cx| {
                match res {
                    Ok(ws) => {
                        app_root.state.update(cx, |s, _| {
                            s.apply_host_stack_workspace(ws, StackSourceKind::GitRepo);
                            s.push_notification(
                                NotificationSeverity::Info,
                                "Git Pull & Rebuild completed",
                                stack_name.clone(),
                            );
                        });
                        app_root.sync_stack_editor_from_state(window, cx);
                        app_root.trigger_host_refresh(cx);
                    }
                    Err(err) => {
                        app_root.state.update(cx, |s, _| {
                            s.compose_busy_message = None;
                            s.push_notification(
                                NotificationSeverity::Error,
                                "Git Pull & Rebuild failed",
                                err.to_string(),
                            );
                        });
                    }
                }
                cx.notify();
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

    pub fn trigger_confirmed_action(&mut self, cx: &mut Context<Self>) {
        let (action_opt, host_opt, engine_opt, remove_dependents) =
            self.state.update(cx, |s, _| {
                let act = s.pending_confirm.take();
                if act.is_none() {
                    s.active_overlay = ActiveOverlay::None;
                }
                (
                    act,
                    s.active_host().cloned(),
                    s.engine.clone(),
                    s.remove_dependents_checked,
                )
            });
        let Some(action) = action_opt else {
            cx.notify();
            return;
        };
        let (Some(host), Some(engine)) = (host_opt, engine_opt) else {
            self.state.update(cx, |s, _| s.close_overlay());
            cx.notify();
            return;
        };

        self.state.update(cx, |s, _| {
            s.close_overlay();
        });
        cx.notify();

        let action_for_retry = action.clone();
        let task = cx.background_executor().spawn(async move {
            let res: Result<(), EngineError> = match &action {
                ConfirmActionKind::RemoveContainer { id, .. } => {
                    engine.remove_container(&host, id, true, remove_dependents)
                }
                ConfirmActionKind::BulkRemoveContainers { ids } => ids
                    .iter()
                    .try_for_each(|id| engine.remove_container(&host, id, true, remove_dependents)),
                ConfirmActionKind::RemoveImage { id, .. } => engine.remove_image(&host, id, false),
                ConfirmActionKind::RemoveVolume { name } => {
                    engine.remove_volume(&host, name, false)
                }
                ConfirmActionKind::RemoveNetwork { id, .. } => engine.remove_network(&host, id),
                ConfirmActionKind::RemovePod { id, .. } => engine.remove_pod(&host, id, true),
            };
            res
        });

        cx.spawn(async move |this, cx| {
            let res = task.await;
            let _ = this.update(cx, |app_root, cx| {
                match res {
                    Ok(()) => {
                        app_root.state.update(cx, |s, _| {
                            s.selected_containers.clear();
                            s.push_notification(
                                NotificationSeverity::Info,
                                "Resource removed",
                                "Action completed cleanly.",
                            );
                        });
                        app_root.trigger_host_refresh(cx);
                    }
                    Err(EngineError::WriteLocked { .. }) => {
                        app_root.state.update(cx, |s, _| {
                            s.pending_confirm = Some(action_for_retry);
                            s.active_overlay = ActiveOverlay::SafeModeUnlock;
                        });
                    }
                    Err(err) => {
                        app_root.state.update(cx, |s, _| {
                            s.push_notification(
                                NotificationSeverity::Error,
                                "Remove failed",
                                err.to_string(),
                            );
                        });
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn start_pty_poll_loop(&mut self, cx: &mut Context<Self>) {
        if self._pty_poll_task.is_some() {
            return;
        }
        self._pty_poll_task = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(50))
                    .await;
                let Ok((engine_opt, interactive_ids, current_revs)) =
                    this.read_with(cx, |root, cx| {
                        let s = root.state.read(cx);
                        let ids: Vec<String> = s
                            .sessions
                            .iter()
                            .filter(|sess| {
                                matches!(
                                    sess.kind,
                                    DrawerSessionKind::Terminal | DrawerSessionKind::HostShell
                                )
                            })
                            .map(|sess| sess.id.clone())
                            .collect();
                        let revs: Vec<(String, Option<(u64, bool)>)> = ids
                            .iter()
                            .map(|id| {
                                let info = s
                                    .terminal_screens
                                    .get(id)
                                    .map(|snap| (snap.revision, snap.alive));
                                (id.clone(), info)
                            })
                            .collect();
                        (s.engine.clone(), ids, revs)
                    })
                else {
                    break;
                };
                if interactive_ids.is_empty() {
                    continue;
                }
                let Some(engine) = engine_opt else {
                    continue;
                };
                let mut updates = Vec::new();
                for (id, prev) in current_revs {
                    if let Some(snap) = engine.poll_pty_snapshot(&id)
                        && prev != Some((snap.revision, snap.alive))
                    {
                        updates.push((id, snap));
                    }
                }
                if !updates.is_empty() {
                    let _ = this.update(cx, |app_root, cx| {
                        app_root.state.update(cx, |s, _| {
                            for (id, snap) in updates {
                                s.terminal_screens.insert(id, snap);
                            }
                        });
                        cx.notify();
                    });
                }
            }
        }));
    }

    pub fn trigger_open_container_shell(
        &mut self,
        id: ContainerId,
        name: String,
        is_running: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (host_opt, engine_opt, cols, rows) = {
            let s = self.state.read(cx);
            let (cols, rows) = terminal_view::compute_terminal_grid_size(
                f32::from(window.viewport_size().width),
                s.drawer_height,
                s.sidebar_collapsed,
            );
            (s.active_host().cloned(), s.engine.clone(), cols, rows)
        };
        let Some(host) = host_opt else {
            return;
        };
        let key = SessionKey::new(host.id.clone(), SessionKind::ContainerShell, id.as_str());
        let slug = key.slug();
        let title = format!("{name} (sh)");
        self.state.update(cx, |s, _| {
            s.open_session(key.clone(), title);
            if !is_running {
                s.push_session_line(
                    &key,
                    format!("# container '{name}' is not running. Start the container first to open an interactive shell."),
                );
                s.push_notification(
                    NotificationSeverity::Warning,
                    format!("Container {name} is stopped"),
                    "Start the container before attaching an interactive shell.",
                );
            } else if s
                .sessions
                .iter()
                .find(|x| x.id == slug)
                .is_some_and(|x| x.lines.is_empty())
            {
                s.push_session_line(&key, format!("# connecting PTY shell to container {name}..."));
            }
        });
        if is_running {
            self.terminal_focus_handle.focus(window, cx);
            self.start_pty_poll_loop(cx);
        }
        cx.notify();

        if !is_running {
            return;
        }
        let Some(engine) = engine_opt else {
            return;
        };
        if let Some(existing) = engine.poll_pty_snapshot(&slug) {
            self.state.update(cx, |s, _| {
                s.terminal_screens.insert(slug.clone(), existing);
            });
            cx.notify();
            return;
        }

        let cid = id.as_str().to_string();
        let slug_bg = slug.clone();
        let task = cx.background_executor().spawn(async move {
            engine.open_pty_terminal(
                &slug_bg,
                &host,
                &TerminalLaunchSpec::ContainerShell { container_id: cid },
                cols,
                rows,
            )
        });
        let key_err = key;
        cx.spawn(async move |this, cx| {
            let res = task.await;
            let _ = this.update(cx, |app_root, cx| {
                app_root.state.update(cx, |s, _| match res {
                    Ok(snap) => {
                        s.terminal_screens.insert(slug, snap);
                    }
                    Err(err) => {
                        s.push_session_line(&key_err, format!("[error] {err}"));
                        s.push_notification(
                            NotificationSeverity::Error,
                            "Container terminal failed",
                            err.to_string(),
                        );
                    }
                });
                cx.notify();
            });
        })
        .detach();
    }

    pub fn trigger_open_host_shell(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (host_opt, engine_opt, cols, rows) = {
            let s = self.state.read(cx);
            let (cols, rows) = terminal_view::compute_terminal_grid_size(
                f32::from(window.viewport_size().width),
                s.drawer_height,
                s.sidebar_collapsed,
            );
            (s.active_host().cloned(), s.engine.clone(), cols, rows)
        };
        let Some(host) = host_opt else {
            return;
        };
        let key = SessionKey::new(host.id.clone(), SessionKind::HostShell, "host-shell");
        let slug = key.slug();
        let host_label = host.label.clone();
        self.state.update(cx, |s, _| {
            s.open_session(key.clone(), format!("Host · {host_label}"));
            if s.sessions
                .iter()
                .find(|x| x.id == slug)
                .is_some_and(|x| x.lines.is_empty())
            {
                s.push_session_line(
                    &key,
                    format!("# starting interactive host shell on {host_label}..."),
                );
            }
        });
        self.terminal_focus_handle.focus(window, cx);
        self.start_pty_poll_loop(cx);
        cx.notify();

        let Some(engine) = engine_opt else {
            return;
        };
        if let Some(existing) = engine.poll_pty_snapshot(&slug) {
            self.state.update(cx, |s, _| {
                s.terminal_screens.insert(slug.clone(), existing);
            });
            cx.notify();
            return;
        }

        let slug_bg = slug.clone();
        let task = cx.background_executor().spawn(async move {
            engine.open_pty_terminal(&slug_bg, &host, &TerminalLaunchSpec::HostShell, cols, rows)
        });
        let key_err = key;
        cx.spawn(async move |this, cx| {
            let res = task.await;
            let _ = this.update(cx, |app_root, cx| {
                app_root.state.update(cx, |s, _| match res {
                    Ok(snap) => {
                        s.terminal_screens.insert(slug, snap);
                    }
                    Err(err) => {
                        s.push_session_line(&key_err, format!("[error] {err}"));
                        s.push_notification(
                            NotificationSeverity::Error,
                            "Host terminal failed",
                            err.to_string(),
                        );
                    }
                });
                cx.notify();
            });
        })
        .detach();
    }

    pub fn trigger_terminal_bytes(
        &mut self,
        session_id: &str,
        bytes: Vec<u8>,
        cx: &mut Context<Self>,
    ) {
        let Some(engine) = self.state.read(cx).engine.clone() else {
            return;
        };
        let sid = session_id.to_string();
        if bytes.len() > 256 {
            let task = cx
                .background_executor()
                .spawn(async move { engine.write_pty_bytes(&sid, &bytes) });
            let sid_err = session_id.to_string();
            cx.spawn(async move |this, cx| {
                if let Err(err) = task.await {
                    let _ = this.update(cx, |app_root, cx| {
                        app_root.state.update(cx, |s, _| {
                            if let Some(sess) = s.sessions.iter_mut().find(|x| x.id == sid_err) {
                                sess.lines.push(format!("[error] {err}"));
                            }
                        });
                        cx.notify();
                    });
                }
            })
            .detach();
            return;
        }
        if let Err(err) = engine.write_pty_bytes(&sid, &bytes) {
            self.state.update(cx, |s, _| {
                if let Some(sess) = s.sessions.iter_mut().find(|x| x.id == sid) {
                    sess.lines.push(format!("[error] {err}"));
                }
            });
            cx.notify();
        } else if let Some(snap) = engine.poll_pty_snapshot(&sid) {
            self.state.update(cx, |s, _| {
                s.terminal_screens.insert(sid, snap);
            });
            cx.notify();
        }
    }

    pub fn sync_active_pty_size(&mut self, window: &Window, cx: &mut Context<Self>) {
        let (engine_opt, active_id_opt, cols, rows) = {
            let s = self.state.read(cx);
            let active_id = s
                .active_session_id
                .as_deref()
                .and_then(|id| s.sessions.iter().find(|x| x.id == id))
                .or_else(|| s.sessions.first())
                .filter(|sess| {
                    matches!(
                        sess.kind,
                        DrawerSessionKind::Terminal | DrawerSessionKind::HostShell
                    )
                })
                .map(|sess| sess.id.clone());
            let drawer_h = if s.drawer_maximized {
                (f32::from(window.viewport_size().height) - 120.0).max(260.0)
            } else {
                s.drawer_height
            };
            let (cols, rows) = terminal_view::compute_terminal_grid_size(
                f32::from(window.viewport_size().width),
                drawer_h,
                s.sidebar_collapsed,
            );
            (s.engine.clone(), active_id, cols, rows)
        };
        if let (Some(engine), Some(active_id)) = (engine_opt, active_id_opt) {
            let _ = engine.resize_pty(&active_id, cols, rows);
            if let Some(snap) = engine.poll_pty_snapshot(&active_id) {
                self.state.update(cx, |s, _| {
                    s.terminal_screens.insert(active_id, snap);
                });
            }
        }
    }

    pub fn trigger_open_external_terminal(
        &mut self,
        container_id: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let (host_opt, engine_opt) = {
            let s = self.state.read(cx);
            (s.active_host().cloned(), s.engine.clone())
        };
        let (Some(host), Some(engine)) = (host_opt, engine_opt) else {
            return;
        };
        if let Err(err) = engine.open_external_terminal(&host, container_id.as_deref()) {
            self.state.update(cx, |s, _| {
                s.push_notification(
                    NotificationSeverity::Error,
                    "External terminal failed",
                    err.to_string(),
                );
            });
            cx.notify();
        }
    }
}
