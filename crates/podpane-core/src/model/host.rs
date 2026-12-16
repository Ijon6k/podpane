use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::diagnostic::DiagnosticError;

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct HostId(pub String);

impl HostId {
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RuntimeKind {
    Docker,
    PodmanRootful,
    PodmanRootless,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum SshAuthMethod {
    #[default]
    Auto,
    KeyFile,
    Password,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum HostTransport {
    LocalUnixSocket {
        path: PathBuf,
    },
    WindowsNamedPipe {
        pipe_name: String,
    },
    WslDistro {
        distro_name: String,
        socket_path: String,
    },
    RemoteSsh {
        alias: String,
        hostname: String,
        port: u16,
        user: String,
        #[serde(default)]
        auth_method: SshAuthMethod,
        identity_file: Option<PathBuf>,
        proxy_jump: Option<String>,
        socket_path: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum HostStatus {
    Connected { rtt_ms: Option<u32> },
    Reconnecting { attempt: u32 },
    Stopped,
    SocketInactive,
    Error(DiagnosticError),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct HostProfile {
    pub id: HostId,
    pub label: String,
    pub runtime: RuntimeKind,
    pub runtime_version: Option<String>,
    pub transport: HostTransport,
    pub status: HostStatus,
    pub safe_mode_default: bool,
}

impl HostProfile {
    pub fn new(
        id: HostId,
        label: impl Into<String>,
        runtime: RuntimeKind,
        transport: HostTransport,
    ) -> Self {
        let safe_mode_default = matches!(transport, HostTransport::RemoteSsh { .. });
        Self {
            id,
            label: label.into(),
            runtime,
            runtime_version: None,
            transport,
            status: HostStatus::Stopped,
            safe_mode_default,
        }
    }

    pub fn is_remote_ssh(&self) -> bool {
        matches!(self.transport, HostTransport::RemoteSsh { .. })
    }
}
