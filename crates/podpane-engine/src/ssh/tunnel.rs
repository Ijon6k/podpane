use std::collections::HashMap;
use std::sync::Arc;

use podpane_core::model::HostId;
use tokio::net::TcpListener;
use tokio::task::JoinHandle;

use crate::error::EngineError;
use crate::ssh::session::SshSession;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PortForwardSpec {
    pub id: String,
    pub host_id: HostId,
    pub local_port: u16,
    pub remote_host: String,
    pub remote_port: u16,
}

struct ActiveTunnel {
    spec: PortForwardSpec,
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
        if self.tunnels.contains_key(&spec.id) {
            return Err(EngineError::InvalidInput(format!(
                "tunnel '{}' is already active",
                spec.id
            )));
        }

        // Loopback bind only so forwarded ports are never exposed on LAN interfaces.
        let listener = TcpListener::bind(("127.0.0.1", spec.local_port))
            .await
            .map_err(|e| {
                EngineError::Transport(format!("failed to bind 127.0.0.1:{}: {e}", spec.local_port))
            })?;
        let bound_port = listener
            .local_addr()
            .map_err(|e| EngineError::Transport(e.to_string()))?
            .port();

        let remote_host = spec.remote_host.clone();
        let remote_port = spec.remote_port;
        let tunnel_id = spec.id.clone();

        let task = tokio::spawn(async move {
            while let Ok((mut local_stream, _)) = listener.accept().await {
                let ssh = Arc::clone(&session);
                let host = remote_host.clone();
                tokio::spawn(async move {
                    if let Ok(mut remote_stream) = ssh.open_direct_tcpip(&host, remote_port).await {
                        let _ =
                            tokio::io::copy_bidirectional(&mut local_stream, &mut remote_stream)
                                .await;
                    }
                });
            }
        });

        let mut stored_spec = spec;
        stored_spec.local_port = bound_port;
        self.tunnels.insert(
            tunnel_id,
            ActiveTunnel {
                spec: stored_spec,
                task,
            },
        );

        Ok(bound_port)
    }

    pub fn stop_tunnel(&mut self, id: &str) -> bool {
        if let Some(entry) = self.tunnels.remove(id) {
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
