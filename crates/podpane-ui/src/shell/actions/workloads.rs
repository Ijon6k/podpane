use gpui_kit::Context;
use podpane_core::model::{ContainerId, ImageId};
use podpane_engine::{EngineError, SessionKey, SessionKind};

use crate::shell::actions::schedule_toast_dismiss;
use crate::shell::{AppRoot, ContainerBulkAction};
use crate::state::{ActiveOverlay, ConfirmActionKind, PendingContainerOp};

impl AppRoot {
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
        let cid = id.clone();
        let task = cx.background_executor().spawn(async move {
            let inspect = engine.inspect_container(&host, &cid)?;
            let diff = engine.container_changes(&host, &cid).unwrap_or_default();
            Ok::<_, EngineError>((inspect, diff))
        });
        cx.spawn(async move |this, cx| {
            let res = task.await;
            let _ = this.update(cx, |app_root, cx| {
                if let Ok((inspect, diff)) = res {
                    app_root.state.update(cx, |s, _| {
                        s.apply_container_inspect_result(&id, inspect, diff);
                    });
                }
                cx.notify();
            });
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
        let iid = id.clone();
        let task = cx
            .background_executor()
            .spawn(async move { engine.inspect_image(&host, &iid) });
        cx.spawn(async move |this, cx| {
            let res = task.await;
            let _ = this.update(cx, |app_root, cx| {
                if let Ok((inspect, layers)) = res {
                    app_root.state.update(cx, |s, _| {
                        s.apply_image_inspect_result(&id, inspect, layers);
                    });
                }
                cx.notify();
            });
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
        self.state.update(cx, |s, _| {
            s.open_session(key.clone(), format!("Logs · {name}"));
            s.push_session_line(&key, format!("# fetching logs for {name}..."));
        });
        cx.notify();

        let Some(engine) = engine_opt else {
            return;
        };
        let key_bg = key;
        let task = cx
            .background_executor()
            .spawn(async move { engine.fetch_container_logs(&host, &id, 250) });
        cx.spawn(async move |this, cx| {
            let res = task.await;
            let _ = this.update(cx, |app_root, cx| {
                app_root.state.update(cx, |s, _| match res {
                    Ok(lines) if lines.is_empty() => {
                        s.push_session_line(&key_bg, "# (no log output recorded yet)");
                    }
                    Ok(lines) => {
                        for line in lines {
                            s.push_session_line(&key_bg, line);
                        }
                    }
                    Err(err) => {
                        s.push_session_line(&key_bg, format!("[error] {err}"));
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
        let (host_opt, engine_opt, filtered_ids, target_label) = {
            let s = self.state.read(cx);
            let allowed: Vec<ContainerId> = ids
                .into_iter()
                .filter(|id| !s.pending_container_ops.contains_key(id))
                .collect();
            let label = if allowed.len() == 1 {
                s.containers
                    .iter()
                    .find(|c| c.id == allowed[0])
                    .map_or_else(|| allowed[0].as_str().to_string(), |c| c.name.clone())
            } else {
                format!("{} containers", allowed.len())
            };
            (s.active_host().cloned(), s.engine.clone(), allowed, label)
        };
        if filtered_ids.is_empty() {
            return;
        }
        let (Some(host), Some(engine)) = (host_opt, engine_opt) else {
            return;
        };

        let (op, verb_prog, verb_done) = match action {
            ContainerBulkAction::Start => (PendingContainerOp::Starting, "Starting", "Started"),
            ContainerBulkAction::Stop => (PendingContainerOp::Stopping, "Stopping", "Stopped"),
            ContainerBulkAction::Restart => {
                (PendingContainerOp::Restarting, "Restarting", "Restarted")
            }
        };
        let toast_id = format!(
            "ctr-op-{}-{}",
            verb_done.to_ascii_lowercase(),
            filtered_ids.first().map_or("batch", |id| id.as_str())
        );

        self.state.update(cx, |s, _| {
            for id in &filtered_ids {
                s.pending_container_ops.insert(id.clone(), op);
            }
            s.start_background_task(
                toast_id.clone(),
                format!("{verb_prog} {target_label}"),
                format!("Executing {verb_prog} on {}...", host.label),
            );
        });
        cx.notify();

        let ids_bg = filtered_ids.clone();
        let task = cx.background_executor().spawn(async move {
            for id in &ids_bg {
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
                app_root.state.update(cx, |s, _| {
                    for id in &filtered_ids {
                        s.pending_container_ops.remove(id);
                    }
                });
                match res {
                    Ok(()) => {
                        app_root.state.update(cx, |s, _| {
                            s.finish_background_task_success(
                                &toast_id,
                                format!("{verb_done} {target_label}"),
                                None,
                            );
                        });
                        schedule_toast_dismiss(cx, toast_id, 4);
                        app_root.run_host_refresh_inner(false, cx);
                    }
                    Err(EngineError::WriteLocked { .. }) => {
                        app_root.state.update(cx, |s, _| {
                            s.dismiss_toast(&toast_id);
                            s.tasks.retain(|t| t.id != toast_id);
                            s.active_overlay = ActiveOverlay::SafeModeUnlock;
                        });
                    }
                    Err(err) => {
                        let detail = err.to_string();
                        app_root.state.update(cx, |s, _| {
                            s.finish_background_task_error(
                                &toast_id,
                                format!(
                                    "Failed to {} {target_label}",
                                    verb_done.to_ascii_lowercase()
                                ),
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

        let (label, marked_container_ids): (String, Vec<ContainerId>) = match &action {
            ConfirmActionKind::RemoveContainer { id, name } => (name.clone(), vec![id.clone()]),
            ConfirmActionKind::BulkRemoveContainers { ids } => {
                (format!("{} containers", ids.len()), ids.clone())
            }
            ConfirmActionKind::RemoveImage { label, .. } => (label.clone(), Vec::new()),
            ConfirmActionKind::RemoveVolume { name } => (name.clone(), Vec::new()),
            ConfirmActionKind::RemoveNetwork { name, .. } => (name.clone(), Vec::new()),
            ConfirmActionKind::RemovePod { name, .. } => (name.clone(), Vec::new()),
        };

        let toast_id = format!("rm-action-{label}");
        self.state.update(cx, |s, _| {
            s.close_overlay();
            for cid in &marked_container_ids {
                s.pending_container_ops
                    .insert(cid.clone(), PendingContainerOp::Removing);
            }
            s.start_background_task(
                toast_id.clone(),
                format!("Removing {label}..."),
                format!("Deleting {label} on {}...", host.label),
            );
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
                app_root.state.update(cx, |s, _| {
                    for cid in &marked_container_ids {
                        s.pending_container_ops.remove(cid);
                    }
                });
                match res {
                    Ok(()) => {
                        app_root.state.update(cx, |s, _| {
                            s.selected_containers.clear();
                            s.finish_background_task_success(
                                &toast_id,
                                format!("Removed {label}"),
                                None,
                            );
                        });
                        schedule_toast_dismiss(cx, toast_id, 4);
                        app_root.run_host_refresh_inner(false, cx);
                    }
                    Err(EngineError::WriteLocked { .. }) => {
                        app_root.state.update(cx, |s, _| {
                            s.dismiss_toast(&toast_id);
                            s.tasks.retain(|t| t.id != toast_id);
                            s.pending_confirm = Some(action_for_retry);
                            s.active_overlay = ActiveOverlay::SafeModeUnlock;
                        });
                    }
                    Err(err) => {
                        let detail = err.to_string();
                        app_root.state.update(cx, |s, _| {
                            s.finish_background_task_error(
                                &toast_id,
                                format!("Failed to remove {label}"),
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
}
