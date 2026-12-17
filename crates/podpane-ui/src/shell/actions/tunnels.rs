use gpui_kit::Context;

use crate::shell::AppRoot;
use crate::shell::actions::schedule_toast_dismiss;

impl AppRoot {
    pub fn trigger_start_ssh_tunnel(
        &mut self,
        tunnel_key: String,
        container_name: String,
        preferred_local_port: u16,
        remote_port: u16,
        cx: &mut Context<Self>,
    ) {
        let (host_opt, engine_opt) = {
            let s = self.state.read(cx);
            (s.active_host().cloned(), s.engine.clone())
        };
        let (Some(host), Some(engine)) = (host_opt, engine_opt) else {
            return;
        };

        let toast_id = format!("tunnel-{tunnel_key}");
        self.state.update(cx, |s, _| {
            s.start_background_task(
                toast_id.clone(),
                format!("Starting SSH tunnel for {container_name}"),
                format!("Binding 127.0.0.1:{preferred_local_port} → remote :{remote_port}"),
            );
        });
        cx.notify();

        let key_bg = tunnel_key.clone();
        let task = cx.background_executor().spawn(async move {
            engine.start_ssh_tunnel(&host, &key_bg, preferred_local_port, remote_port)
        });
        cx.spawn(async move |this, cx| {
            let res = task.await;
            let _ = this.update(cx, |app_root, cx| {
                match res {
                    Ok(info) => {
                        let lp = info.local_port;
                        let rp = info.remote_port;
                        app_root.state.update(cx, |s, _| {
                            s.active_ssh_tunnels.insert(tunnel_key, info);
                            s.finish_background_task_success(
                                &toast_id,
                                format!("Tunnel active: 127.0.0.1:{lp}"),
                                Some(format!("Forwarding to remote 127.0.0.1:{rp}")),
                            );
                        });
                        schedule_toast_dismiss(cx, toast_id, 4);
                    }
                    Err(err) => {
                        let detail = err.to_string();
                        app_root.state.update(cx, |s, _| {
                            s.finish_background_task_error(
                                &toast_id,
                                format!("Tunnel failed for {container_name}"),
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

    pub fn trigger_stop_ssh_tunnel(&mut self, tunnel_key: String, cx: &mut Context<Self>) {
        let Some(engine) = self.state.read(cx).engine.clone() else {
            return;
        };
        let toast_id = format!("tunnel-stop-{tunnel_key}");
        self.state.update(cx, |s, _| {
            s.start_background_task(
                toast_id.clone(),
                "Stopping SSH tunnel",
                "Closing local port listener...".to_string(),
            );
        });
        cx.notify();

        let key_bg = tunnel_key.clone();
        let task = cx
            .background_executor()
            .spawn(async move { engine.stop_ssh_tunnel(&key_bg) });
        cx.spawn(async move |this, cx| {
            let _ = task.await;
            let _ = this.update(cx, |app_root, cx| {
                app_root.state.update(cx, |s, _| {
                    s.active_ssh_tunnels.remove(&tunnel_key);
                    s.finish_background_task_success(&toast_id, "SSH local tunnel stopped", None);
                });
                schedule_toast_dismiss(cx, toast_id, 4);
                cx.notify();
            });
        })
        .detach();
    }
}
