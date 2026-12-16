use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ContainerId(pub String);

impl ContainerId {
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ContainerState {
    Running,
    Paused,
    Restarting,
    Exited { exit_code: i64, oom_killed: bool },
    Created,
    Dead,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct PortBinding {
    pub host_ip: Option<String>,
    pub host_port: u16,
    pub container_port: u16,
    pub protocol: String,
    pub ssh_tunnel_port: Option<u16>,
}

impl PortBinding {
    pub fn new(host_port: u16, container_port: u16, protocol: impl Into<String>) -> Self {
        Self {
            host_ip: None,
            host_port,
            container_port,
            protocol: protocol.into(),
            ssh_tunnel_port: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ContainerSummary {
    pub id: ContainerId,
    pub name: String,
    pub image: String,
    pub stack: Option<String>,
    pub compose_working_dir: Option<String>,
    pub state: ContainerState,
    pub ports: Vec<PortBinding>,
    pub cpu_percent: f64,
    pub memory_bytes: u64,
    #[serde(default)]
    pub net_rx_bytes: u64,
    #[serde(default)]
    pub net_tx_bytes: u64,
    #[serde(default)]
    pub pids: u64,
    pub created_unix: i64,
    pub update_available: bool,
}

impl ContainerSummary {
    pub fn new(
        id: ContainerId,
        name: impl Into<String>,
        image: impl Into<String>,
        state: ContainerState,
    ) -> Self {
        Self {
            id,
            name: name.into(),
            image: image.into(),
            stack: None,
            compose_working_dir: None,
            state,
            ports: Vec::new(),
            cpu_percent: 0.0,
            memory_bytes: 0,
            net_rx_bytes: 0,
            net_tx_bytes: 0,
            pids: 0,
            created_unix: 0,
            update_available: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct StackGroup {
    pub name: String,
    pub working_dir: Option<String>,
    pub running_count: usize,
    pub total_count: usize,
}

impl StackGroup {
    pub fn new(name: impl Into<String>, running_count: usize, total_count: usize) -> Self {
        Self {
            name: name.into(),
            working_dir: None,
            running_count,
            total_count,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct MountSpec {
    pub source: String,
    pub destination: String,
    pub mode: String,
    pub read_only: bool,
}

impl MountSpec {
    pub fn new(source: impl Into<String>, destination: impl Into<String>, read_only: bool) -> Self {
        Self {
            source: source.into(),
            destination: destination.into(),
            mode: if read_only { "ro" } else { "rw" }.to_string(),
            read_only,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WritableDiffKind {
    Added,
    Modified,
    Deleted,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WritableDiffEntry {
    pub kind: WritableDiffKind,
    pub path: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ContainerInspect {
    pub summary: ContainerSummary,
    pub command: Vec<String>,
    pub entrypoint: Vec<String>,
    pub working_dir: String,
    pub restart_policy: String,
    pub env: BTreeMap<String, String>,
    pub mounts: Vec<MountSpec>,
    pub labels: BTreeMap<String, String>,
    pub network_ips: BTreeMap<String, String>,
}

impl ContainerInspect {
    pub fn new(summary: ContainerSummary) -> Self {
        Self {
            summary,
            command: Vec::new(),
            entrypoint: Vec::new(),
            working_dir: String::new(),
            restart_policy: String::new(),
            env: BTreeMap::new(),
            mounts: Vec::new(),
            labels: BTreeMap::new(),
            network_ips: BTreeMap::new(),
        }
    }
}
