use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PodId(pub String);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PodMemberRole {
    Infra,
    Container,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct PodSummary {
    pub id: PodId,
    pub name: String,
    pub status: String,
    pub infra_id: Option<String>,
    pub shared_namespaces: Vec<String>,
    pub ports: Vec<String>,
    pub container_count: usize,
    /// Container names reported by the runtime for this pod, when available.
    #[serde(default)]
    pub container_names: Vec<String>,
}

impl PodSummary {
    pub fn new(id: PodId, name: impl Into<String>, status: impl Into<String>) -> Self {
        Self {
            id,
            name: name.into(),
            status: status.into(),
            infra_id: None,
            shared_namespaces: Vec::new(),
            ports: Vec::new(),
            container_count: 0,
            container_names: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum QuadletKind {
    Container,
    Pod,
    Network,
    Volume,
    Kube,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SystemdScope {
    UserRootless,
    SystemRootful,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SystemdActiveState {
    ActiveRunning,
    ActiveExited,
    InactiveDead,
    Failed,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LingerStatus {
    Enabled,
    Disabled,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct QuadletUnit {
    pub file_name: String,
    pub kind: QuadletKind,
    pub service_name: String,
    pub scope: SystemdScope,
    pub active_state: SystemdActiveState,
    pub main_pid: Option<u32>,
    pub needs_reload: bool,
}

impl QuadletUnit {
    pub fn new(
        file_name: impl Into<String>,
        kind: QuadletKind,
        service_name: impl Into<String>,
        scope: SystemdScope,
    ) -> Self {
        Self {
            file_name: file_name.into(),
            kind,
            service_name: service_name.into(),
            scope,
            active_state: SystemdActiveState::Unknown,
            main_pid: None,
            needs_reload: false,
        }
    }
}
