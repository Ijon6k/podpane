use gpui_kit::{Context, Window};
use podpane_core::model::HostStatus;
use podpane_core::safety::WriteLockGuard;
use podpane_engine::{
    ComposeAction, EngineError, SessionKey, SessionKind, build_compose_command,
    build_git_clone_command, build_git_pull_rebuild_command, collect_importable_local_stack_files,
    posix_join, validate_stack_file_name,
};

use crate::shell::AppRoot;
use crate::state::{
    ActiveOverlay, AppRoute, BackgroundTask, NotificationSeverity, StackSourceKind,
    strip_ansi_codes,
};

impl AppRoot {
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
        let (dir_to_load, already_populated) = self.state.update(cx, |s, _| {
            s.navigate(AppRoute::Deploy);
            s.deploy_sub_tab = crate::state::DeploySubTab::Compose;
            let has_engine = s.engine.is_some();
            let host_connected = s
                .active_host()
                .is_some_and(|h| matches!(h.status, HostStatus::Connected { .. }));
            if let Some((dir, has_files)) = s
                .stack_folders
                .iter()
                .find(|f| f.name == stack_name)
                .map(|f| (f.directory.clone(), !f.files.is_empty()))
            {
                if has_files {
                    s.select_stack_folder_in_ui(stack_name);
                }
                let should_load = !dir.is_empty() && (!has_files || (has_engine && host_connected));
                (should_load.then_some(dir), has_files)
            } else {
                (None, false)
            }
        });
        if already_populated {
            self.sync_stack_editor_from_state(window, cx);
            cx.notify();
        }
        if let Some(dir) = dir_to_load {
            self.trigger_open_host_stack(dir, window, cx);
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
        let task_id = format!("open-stack:{dir_path}");
        self.state.update(cx, |s, _| {
            s.host_browser_loading = false;
            s.close_overlay();
            s.compose_busy_message = Some(format!("Loading {dir_path}..."));
            s.start_background_task(
                task_id.clone(),
                "Opening Stack Folder",
                format!("Reading files from {dir_path}..."),
            );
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
                        let file_count = ws.files.len();
                        let ws_name = ws.name.clone();
                        let ws_dir = ws.directory.clone();
                        app_root.state.update(cx, |s, _| {
                            s.apply_host_stack_workspace(ws, source_kind);
                            let detail = if file_count == 0 {
                                format!("{ws_dir} (no editable text files found)")
                            } else {
                                format!("{file_count} files loaded from {ws_dir}")
                            };
                            s.finish_background_task_success(
                                &task_id,
                                format!("Opened {ws_name}"),
                                Some(detail),
                            );
                        });
                        app_root.sync_stack_editor_from_state(window, cx);
                    }
                    Err(err) => {
                        let err_str = err.to_string();
                        app_root.state.update(cx, |s, _| {
                            s.compose_busy_message = None;
                            s.finish_background_task_error(
                                &task_id,
                                format!("Failed opening {dir_path}"),
                                err_str,
                            );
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
}
