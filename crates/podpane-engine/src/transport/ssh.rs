use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use podpane_core::model::RuntimeKind;

use crate::error::EngineError;
use crate::ssh::session::SshSession;
use crate::transport::{AsyncEngineStream, StreamConnector};

const SSH_STREAM_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RemoteSocketProbe {
    Accessible { path: String, runtime: RuntimeKind },
    PermissionDenied { path: String, runtime: RuntimeKind },
    NotFound,
}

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

pub fn dial_stdio_fallback_commands(prefer_podman: bool) -> [&'static str; 2] {
    if prefer_podman {
        ["podman system dial-stdio", "docker system dial-stdio"]
    } else {
        ["docker system dial-stdio", "podman system dial-stdio"]
    }
}

pub fn parse_remote_socket_probe_output(output: &str) -> RemoteSocketProbe {
    let mut podman_xdg = None;
    let mut podman_uid = None;
    let mut docker_rootful = None;
    let mut podman_rootful = None;
    let mut docker_perm_denied = None;
    let mut podman_perm_denied = None;

    for line in output.lines() {
        let trimmed = line.trim();
        if let Some(p) = trimmed.strip_prefix("PODMAN_XDG=")
            && !p.is_empty()
        {
            podman_xdg = Some(p.to_string());
        } else if let Some(p) = trimmed.strip_prefix("PODMAN_UID=")
            && !p.is_empty()
        {
            podman_uid = Some(p.to_string());
        } else if let Some(p) = trimmed.strip_prefix("DOCKER_ROOTFUL=")
            && !p.is_empty()
        {
            docker_rootful = Some(p.to_string());
        } else if let Some(p) = trimmed.strip_prefix("PODMAN_ROOTFUL=")
            && !p.is_empty()
        {
            podman_rootful = Some(p.to_string());
        } else if let Some(p) = trimmed.strip_prefix("DOCKER_PERM_DENIED=")
            && !p.is_empty()
        {
            docker_perm_denied = Some(p.to_string());
        } else if let Some(p) = trimmed.strip_prefix("PODMAN_PERM_DENIED=")
            && !p.is_empty()
        {
            podman_perm_denied = Some(p.to_string());
        }
    }

    if let Some(path) = podman_xdg {
        return RemoteSocketProbe::Accessible {
            path,
            runtime: RuntimeKind::PodmanRootless,
        };
    }
    if let Some(path) = podman_uid {
        return RemoteSocketProbe::Accessible {
            path,
            runtime: RuntimeKind::PodmanRootless,
        };
    }
    if let Some(path) = docker_rootful {
        return RemoteSocketProbe::Accessible {
            path,
            runtime: RuntimeKind::Docker,
        };
    }
    if let Some(path) = podman_rootful {
        return RemoteSocketProbe::Accessible {
            path,
            runtime: RuntimeKind::PodmanRootful,
        };
    }
    if let Some(path) = docker_perm_denied {
        return RemoteSocketProbe::PermissionDenied {
            path,
            runtime: RuntimeKind::Docker,
        };
    }
    if let Some(path) = podman_perm_denied {
        return RemoteSocketProbe::PermissionDenied {
            path,
            runtime: RuntimeKind::PodmanRootful,
        };
    }
    RemoteSocketProbe::NotFound
}

pub async fn probe_remote_socket(session: &SshSession) -> RemoteSocketProbe {
    let probe_cmd = concat!(
        "if [ -n \"$XDG_RUNTIME_DIR\" ] && [ -S \"$XDG_RUNTIME_DIR/podman/podman.sock\" ] && [ -r \"$XDG_RUNTIME_DIR/podman/podman.sock\" ] && [ -w \"$XDG_RUNTIME_DIR/podman/podman.sock\" ]; then echo \"PODMAN_XDG=$XDG_RUNTIME_DIR/podman/podman.sock\"; ",
        "elif uid=$(id -u) && [ -S \"/run/user/$uid/podman/podman.sock\" ] && [ -r \"/run/user/$uid/podman/podman.sock\" ] && [ -w \"/run/user/$uid/podman/podman.sock\" ]; then echo \"PODMAN_UID=/run/user/$uid/podman/podman.sock\"; ",
        "elif [ -S /var/run/docker.sock ] && [ -r /var/run/docker.sock ] && [ -w /var/run/docker.sock ]; then echo 'DOCKER_ROOTFUL=/var/run/docker.sock'; ",
        "elif [ -S /run/podman/podman.sock ] && [ -r /run/podman/podman.sock ] && [ -w /run/podman/podman.sock ]; then echo 'PODMAN_ROOTFUL=/run/podman/podman.sock'; ",
        "elif [ -S /var/run/docker.sock ]; then echo 'DOCKER_PERM_DENIED=/var/run/docker.sock'; ",
        "elif [ -S /run/podman/podman.sock ]; then echo 'PODMAN_PERM_DENIED=/run/podman/podman.sock'; ",
        "fi"
    );

    match tokio::time::timeout(SSH_STREAM_TIMEOUT, session.exec_command(probe_cmd)).await {
        Ok(Ok(res)) => parse_remote_socket_probe_output(&res.stdout),
        _ => RemoteSocketProbe::NotFound,
    }
}

#[async_trait]
impl StreamConnector for SshSocketConnector {
    async fn connect(&self) -> Result<Box<dyn AsyncEngineStream>, EngineError> {
        let primary_err = match tokio::time::timeout(
            SSH_STREAM_TIMEOUT,
            self.session.open_streamlocal(&self.remote_socket),
        )
        .await
        {
            Ok(Ok(stream)) => return Ok(stream),
            Ok(Err(err)) => err,
            Err(_) => EngineError::Ssh(format!(
                "direct-streamlocal to {} timed out after {}s",
                self.remote_socket,
                SSH_STREAM_TIMEOUT.as_secs()
            )),
        };

        // Agentless fallback when AllowStreamLocalForwarding is disabled or socket differs.
        let avail_out = tokio::time::timeout(
            Duration::from_secs(4),
            self.session.exec_command(
                "command -v podman >/dev/null 2>&1 && echo PODMAN; command -v docker >/dev/null 2>&1 && echo DOCKER",
            ),
        )
        .await
        .ok()
        .and_then(Result::ok)
        .map(|r| r.stdout);

        let commands = dial_stdio_fallback_commands(self.prefer_podman);
        for cmd in commands {
            let tool = cmd
                .split_whitespace()
                .next()
                .unwrap_or_default()
                .to_ascii_uppercase();
            if let Some(ref stdout) = avail_out
                && !stdout.lines().any(|l| l.trim() == tool)
            {
                continue;
            }
            if let Ok(Ok(stream)) =
                tokio::time::timeout(SSH_STREAM_TIMEOUT, self.session.open_exec_stream(cmd)).await
            {
                return Ok(stream);
            }
        }

        Err(primary_err)
    }

    fn endpoint_label(&self) -> String {
        format!(
            "ssh://{}{}",
            self.session.endpoint_label(),
            self.remote_socket
        )
    }
}
