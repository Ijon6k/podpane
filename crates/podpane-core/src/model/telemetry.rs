use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct HostTelemetry {
    pub cpu_percent: f64,
    pub memory_used_bytes: u64,
    pub memory_total_bytes: u64,
    pub net_rx_bytes_per_sec: u64,
    pub net_tx_bytes_per_sec: u64,
    pub storage_used_bytes: u64,
    pub storage_total_bytes: u64,
}

impl Default for HostTelemetry {
    fn default() -> Self {
        Self {
            cpu_percent: 0.0,
            memory_used_bytes: 0,
            memory_total_bytes: 0,
            net_rx_bytes_per_sec: 0,
            net_tx_bytes_per_sec: 0,
            storage_used_bytes: 0,
            storage_total_bytes: 0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ContainerMetricsSample {
    pub container_id: String,
    pub timestamp_unix: i64,
    pub cpu_percent: f64,
    pub memory_bytes: u64,
    pub net_rx_bytes: u64,
    pub net_tx_bytes: u64,
    pub pids: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiskUsageCategory {
    pub label: String,
    pub total_count: usize,
    pub active_count: usize,
    pub size_bytes: u64,
    pub reclaimable_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[non_exhaustive]
pub struct StorageBreakdown {
    pub host_total_bytes: u64,
    pub host_free_bytes: u64,
    pub categories: Vec<DiskUsageCategory>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[non_exhaustive]
pub struct PruneDryRunPlan {
    pub reclaimable_bytes: u64,
    pub target_images: Vec<String>,
    pub target_containers: Vec<String>,
    pub target_volumes: Vec<String>,
    pub build_cache_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProcessEntry {
    pub container_name: String,
    pub pid: String,
    pub user: String,
    pub cpu: String,
    pub memory: String,
    pub command: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EventSeverity {
    Info,
    Warning,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EngineEvent {
    pub timestamp_unix: i64,
    pub resource_type: String,
    pub action: String,
    pub actor_name: String,
    pub actor_id: String,
    pub severity: EventSeverity,
}
