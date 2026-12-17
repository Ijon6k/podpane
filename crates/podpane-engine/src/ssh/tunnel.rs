use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use podpane_core::model::HostId;
use tokio::net::TcpListener;
use tokio::sync::watch;
use tokio::task::JoinHandle;

use crate::error::EngineError;
use crate::ssh::session::SshSession;

const TUNNEL_STOP_GRACE: Duration = Duration::from_secs(1);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PortForwardSpec {
    pub id: String,
    pub host_id: HostId,
    pub local_port: u16,
    pub remote_host: String,
    pub remote_port: u16,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActiveTunnelInfo {
    pub id: String,
    pub local_port: u16,
    pub remote_port: u16,
}

struct ActiveTunnel {
    spec: PortForwardSpec,
    shutdown_tx: watch::Sender<bool>,
    task: JoinHandle<()>,
}

impl std::fmt::Debug for ActiveTunnel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ActiveTunnel")
            .field("spec", &self.spec)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Default)]
pub struct TunnelRegistry {
    tunnels: HashMap<String, ActiveTunnel>,
}

impl TunnelRegistry {
    pub fn new() -> Self {
        Self {
            tunnels: HashMap::new(),
        }
    }

    pub async fn start_tunnel(
        &mut self,
        spec: PortForwardSpec,
        session: Arc<SshSession>,
    ) -> Result<u16, EngineError> {
        if let Some(existing) = self.tunnels.get(&spec.id) {
            return Ok(existing.spec.local_port);
        }

        // Bind strictly on loopback. Try preferred local port first; if occupied, bind ephemeral.
        let listener = match TcpListener::bind(("127.0.0.1", spec.local_port)).await {
            Ok(l) => l,
            Err(err) if err.kind() == std::io::ErrorKind::AddrInUse && spec.local_port != 0 => {
                TcpListener::bind(("127.0.0.1", 0)).await.map_err(|e| {
                    EngineError::Transport(format!(
                        "failed to bind 127.0.0.1:{} (and fallback ephemeral port): {e}",
                        spec.local_port
                    ))
                })?
            }
            Err(err) => {
                return Err(EngineError::Transport(format!(
                    "failed to bind 127.0.0.1:{}: {err}",
                    spec.local_port
                )));
            }
        };

        let bound_port = listener
            .local_addr()
            .map_err(|e| EngineError::Transport(e.to_string()))?
            .port();

        let remote_host = spec.remote_host.clone();
        let remote_port = spec.remote_port;
        let tunnel_id = spec.id.clone();
        let (shutdown_tx, mut shutdown_rx) = watch::channel(false);

        let task = tokio::spawn(async move {
            loop {
                tokio::select! {
                    changed = shutdown_rx.changed() => {
                        if changed.is_err() || *shutdown_rx.borrow() {
                            break;
                        }
                    }
                    accept_res = listener.accept() => {
                        let Ok((mut local_stream, _)) = accept_res else {
                            break;
                        };
                        let ssh = Arc::clone(&session);
                        let host = remote_host.clone();
                        tokio::spawn(async move {
                            if let Ok(mut remote_stream) =
                                ssh.open_direct_tcpip(&host, remote_port).await
                            {
                                let _ = tokio::io::copy_bidirectional(
                                    &mut local_stream,
                                    &mut remote_stream,
                                )
                                .await;
                            }
                        });
                    }
                }
            }
        });

        let mut stored_spec = spec;
        stored_spec.local_port = bound_port;
        self.tunnels.insert(
            tunnel_id,
            ActiveTunnel {
                spec: stored_spec,
                shutdown_tx,
                task,
            },
        );

        Ok(bound_port)
    }

    pub async fn stop_tunnel_async(&mut self, id: &str) -> bool {
        let Some(entry) = self.tunnels.remove(id) else {
            return false;
        };
        let _ = entry.shutdown_tx.send(true);
        let mut task = entry.task;
        if tokio::time::timeout(TUNNEL_STOP_GRACE, &mut task)
            .await
            .is_err()
        {
            task.abort();
            let _ = task.await;
        }
        true
    }

    pub fn stop_tunnel(&mut self, id: &str) -> bool {
        if let Some(entry) = self.tunnels.remove(id) {
            let _ = entry.shutdown_tx.send(true);
            entry.task.abort();
            return true;
        }
        false
    }

    pub fn stop_all_for_host(&mut self, host_id: &HostId) -> usize {
        let keys: Vec<String> = self
            .tunnels
            .iter()
            .filter(|(_, t)| &t.spec.host_id == host_id)
            .map(|(k, _)| k.clone())
            .collect();
        let count = keys.len();
        for key in keys {
            self.stop_tunnel(&key);
        }
        count
    }

    pub fn active_for_host(&self, host_id: &HostId) -> Vec<PortForwardSpec> {
        self.tunnels
            .values()
            .filter(|t| &t.spec.host_id == host_id)
            .map(|t| t.spec.clone())
            .collect()
    }
}
