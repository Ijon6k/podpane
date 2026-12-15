use std::sync::Arc;

use async_trait::async_trait;

use crate::error::EngineError;
use crate::ssh::session::SshSession;
use crate::transport::{AsyncEngineStream, StreamConnector};

#[derive(Clone)]
pub struct SshSocketConnector {
    session: Arc<SshSession>,
    remote_socket: String,
    prefer_podman: bool,
}

impl std::fmt::Debug for SshSocketConnector {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SshSocketConnector")
            .field("remote_socket", &self.remote_socket)
            .field("prefer_podman", &self.prefer_podman)
            .finish()
    }
}

impl SshSocketConnector {
    pub fn new(
        session: Arc<SshSession>,
        remote_socket: impl Into<String>,
        prefer_podman: bool,
    ) -> Self {
        Self {
            session,
            remote_socket: remote_socket.into(),
            prefer_podman,
        }
    }
}

#[async_trait]
impl StreamConnector for SshSocketConnector {
    async fn connect(&self) -> Result<Box<dyn AsyncEngineStream>, EngineError> {
        match self.session.open_streamlocal(&self.remote_socket).await {
            Ok(stream) => Ok(stream),
            Err(primary_err) => {
                // Agentless fallback when AllowStreamLocalForwarding is disabled in sshd.
                let cmd = if self.prefer_podman {
                    "podman system dial-stdio"
                } else {
                    "docker system dial-stdio"
                };
                self.session
                    .open_exec_stream(cmd)
                    .await
                    .map_err(|_| primary_err)
            }
        }
    }

    fn endpoint_label(&self) -> String {
        format!(
            "ssh://{}{}",
            self.session.endpoint_label(),
            self.remote_socket
        )
    }
}
