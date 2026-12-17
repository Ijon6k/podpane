use std::time::Duration;

use gpui_kit::{Context, Window};
use podpane_core::model::ContainerId;
use podpane_engine::{SessionKey, SessionKind, TerminalLaunchSpec};

use crate::shell::{AppRoot, terminal_view};
use crate::state::{DrawerSessionKind, NotificationSeverity};

impl AppRoot {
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
