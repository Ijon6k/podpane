use std::sync::{Arc, RwLock};

use async_trait::async_trait;
use podpane_core::model::{
    ContainerId, ContainerInspect, ContainerMetricsSample, ContainerSummary, EngineEvent, ImageId,
    ImageInspect, ImageLayer, ImageSummary, NetworkId, NetworkSummary, ProcessEntry,
    PruneDryRunPlan, RuntimeKind, StorageBreakdown, VolumeSummary, WritableDiffEntry,
};
use podpane_core::safety::{EngineOperation, WriteLockGuard, WriteLockMode};
use podpane_platform::ssh::shell_escape;

use crate::error::EngineError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PingInfo {
    pub runtime: RuntimeKind,
    pub api_version: Option<String>,
    pub server_header: Option<String>,
    pub rtt_ms: u32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct EngineHostInfo {
    pub mem_total_bytes: u64,
    pub cpus: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RawContainerStat {
    pub sample: ContainerMetricsSample,
    pub cpu_nano: Option<u64>,
    pub system_nano: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LogOptions {
    pub tail: usize,
    pub timestamps: bool,
    pub follow: bool,
}

impl Default for LogOptions {
    fn default() -> Self {
        Self {
            tail: 500,
            timestamps: true,
            follow: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExecResult {
    pub exit_code: i64,
    pub stdout: String,
    pub stderr: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreateNetworkSpec {
    pub name: String,
    pub driver: String,
    pub subnet: Option<String>,
    pub gateway: Option<String>,
    pub internal: bool,
    pub enable_ipv6: bool,
}

#[async_trait]
pub trait ContainerEngine: Send + Sync + std::fmt::Debug {
    async fn ping(&self) -> Result<PingInfo, EngineError>;
    async fn engine_info(&self) -> Result<EngineHostInfo, EngineError>;
    async fn list_containers(&self, all: bool) -> Result<Vec<ContainerSummary>, EngineError>;
    async fn inspect_container(&self, id: &ContainerId) -> Result<ContainerInspect, EngineError>;
    async fn container_changes(
        &self,
        id: &ContainerId,
    ) -> Result<Vec<WritableDiffEntry>, EngineError>;
    async fn start_container(&self, id: &ContainerId) -> Result<(), EngineError>;
    async fn stop_container(
        &self,
        id: &ContainerId,
        timeout_secs: Option<u32>,
    ) -> Result<(), EngineError>;
    async fn kill_container(&self, id: &ContainerId) -> Result<(), EngineError>;
    async fn restart_container(&self, id: &ContainerId) -> Result<(), EngineError>;
    async fn remove_container(
        &self,
        id: &ContainerId,
        force: bool,
        volumes: bool,
        depend: bool,
    ) -> Result<(), EngineError>;
    async fn container_logs(
        &self,
        id: &ContainerId,
        opts: LogOptions,
    ) -> Result<Vec<String>, EngineError>;
    async fn container_stats(
        &self,
        id: &ContainerId,
    ) -> Result<ContainerMetricsSample, EngineError>;
    async fn bulk_container_stats(&self) -> Result<Option<Vec<RawContainerStat>>, EngineError> {
        Ok(None)
    }
    async fn container_top(
        &self,
        id: &ContainerId,
        container_name: &str,
    ) -> Result<Vec<ProcessEntry>, EngineError>;
    async fn stream_events(&self, limit: Option<usize>) -> Result<Vec<EngineEvent>, EngineError>;
    async fn list_images(&self) -> Result<Vec<ImageSummary>, EngineError>;
    async fn inspect_image(&self, id: &ImageId) -> Result<ImageInspect, EngineError>;
    async fn image_history(&self, id: &ImageId) -> Result<Vec<ImageLayer>, EngineError>;
    async fn pull_image(&self, image_ref: &str, platform: Option<&str>) -> Result<(), EngineError>;
    async fn remove_image(&self, id: &ImageId, force: bool) -> Result<(), EngineError>;
    async fn list_volumes(&self) -> Result<Vec<VolumeSummary>, EngineError>;
    async fn create_volume(&self, name: &str, driver: &str) -> Result<VolumeSummary, EngineError>;
    async fn remove_volume(&self, name: &str, force: bool) -> Result<(), EngineError>;
    async fn list_networks(&self) -> Result<Vec<NetworkSummary>, EngineError>;
    async fn create_network(&self, spec: CreateNetworkSpec) -> Result<NetworkId, EngineError>;
    async fn connect_network(
        &self,
        network_id: &NetworkId,
        container_id: &ContainerId,
    ) -> Result<(), EngineError>;
    async fn disconnect_network(
        &self,
        network_id: &NetworkId,
        container_id: &ContainerId,
    ) -> Result<(), EngineError>;
    async fn remove_network(&self, id: &NetworkId) -> Result<(), EngineError>;
    async fn disk_usage(&self) -> Result<StorageBreakdown, EngineError>;
    async fn prune_dry_run(&self) -> Result<PruneDryRunPlan, EngineError>;
    async fn execute_prune(&self) -> Result<u64, EngineError>;
}

#[derive(Debug, Clone)]
pub struct GuardedEngine<E: ContainerEngine> {
    inner: E,
    host_alias: String,
    write_lock: Arc<RwLock<WriteLockMode>>,
}

impl<E: ContainerEngine> GuardedEngine<E> {
    pub fn new(inner: E, host_alias: impl Into<String>, initial_mode: WriteLockMode) -> Self {
        Self {
            inner,
            host_alias: host_alias.into(),
            write_lock: Arc::new(RwLock::new(initial_mode)),
        }
    }

    pub fn with_shared_lock(
        inner: E,
        host_alias: impl Into<String>,
        write_lock: Arc<RwLock<WriteLockMode>>,
    ) -> Self {
        Self {
            inner,
            host_alias: host_alias.into(),
            write_lock,
        }
    }

    pub fn host_alias(&self) -> &str {
        &self.host_alias
    }

    pub fn mode(&self) -> WriteLockMode {
        self.write_lock
            .read()
            .map(|guard| *guard)
            .unwrap_or(WriteLockMode::ReadOnly)
    }

    pub fn set_mode(&self, mode: WriteLockMode) {
        if let Ok(mut guard) = self.write_lock.write() {
            *guard = mode;
        }
    }

    pub fn lock_read_only(&self) {
        self.set_mode(WriteLockMode::ReadOnly);
    }

    pub fn unlock_session(&self) {
        self.set_mode(WriteLockMode::UnlockedSession);
    }

    pub fn authorize(&self, operation: EngineOperation) -> Result<(), EngineError> {
        let mode = self.mode();
        WriteLockGuard::new(mode).authorize(&self.host_alias, operation)?;
        Ok(())
    }

    pub fn inner(&self) -> &E {
        &self.inner
    }
}

#[async_trait]
impl<E: ContainerEngine> ContainerEngine for GuardedEngine<E> {
    async fn ping(&self) -> Result<PingInfo, EngineError> {
        self.authorize(EngineOperation::Ping)?;
        self.inner.ping().await
    }

    async fn engine_info(&self) -> Result<EngineHostInfo, EngineError> {
        self.authorize(EngineOperation::Inspect)?;
        self.inner.engine_info().await
    }

    async fn list_containers(&self, all: bool) -> Result<Vec<ContainerSummary>, EngineError> {
        self.authorize(EngineOperation::ListResources)?;
        self.inner.list_containers(all).await
    }

    async fn inspect_container(&self, id: &ContainerId) -> Result<ContainerInspect, EngineError> {
        self.authorize(EngineOperation::Inspect)?;
        self.inner.inspect_container(id).await
    }

    async fn container_changes(
        &self,
        id: &ContainerId,
    ) -> Result<Vec<WritableDiffEntry>, EngineError> {
        self.authorize(EngineOperation::Inspect)?;
        self.inner.container_changes(id).await
    }

    async fn start_container(&self, id: &ContainerId) -> Result<(), EngineError> {
        self.authorize(EngineOperation::ContainerStart)?;
        self.inner.start_container(id).await
    }

    async fn stop_container(
        &self,
        id: &ContainerId,
        timeout_secs: Option<u32>,
    ) -> Result<(), EngineError> {
        self.authorize(EngineOperation::ContainerStop)?;
        self.inner.stop_container(id, timeout_secs).await
    }

    async fn kill_container(&self, id: &ContainerId) -> Result<(), EngineError> {
        self.authorize(EngineOperation::ContainerKill)?;
        self.inner.kill_container(id).await
    }

    async fn restart_container(&self, id: &ContainerId) -> Result<(), EngineError> {
        self.authorize(EngineOperation::ContainerRestart)?;
        self.inner.restart_container(id).await
    }

    async fn remove_container(
        &self,
        id: &ContainerId,
        force: bool,
        volumes: bool,
        depend: bool,
    ) -> Result<(), EngineError> {
        self.authorize(EngineOperation::ContainerRemove)?;
        self.inner
            .remove_container(id, force, volumes, depend)
            .await
    }

    async fn container_logs(
        &self,
        id: &ContainerId,
        opts: LogOptions,
    ) -> Result<Vec<String>, EngineError> {
        self.authorize(EngineOperation::StreamLogs)?;
        self.inner.container_logs(id, opts).await
    }

    async fn container_stats(
        &self,
        id: &ContainerId,
    ) -> Result<ContainerMetricsSample, EngineError> {
        self.authorize(EngineOperation::StreamStats)?;
        self.inner.container_stats(id).await
    }

    async fn bulk_container_stats(&self) -> Result<Option<Vec<RawContainerStat>>, EngineError> {
        self.authorize(EngineOperation::StreamStats)?;
        self.inner.bulk_container_stats().await
    }

    async fn container_top(
        &self,
        id: &ContainerId,
        container_name: &str,
    ) -> Result<Vec<ProcessEntry>, EngineError> {
        self.authorize(EngineOperation::Inspect)?;
        self.inner.container_top(id, container_name).await
    }

    async fn stream_events(&self, limit: Option<usize>) -> Result<Vec<EngineEvent>, EngineError> {
        self.authorize(EngineOperation::StreamEvents)?;
        self.inner.stream_events(limit).await
    }

    async fn list_images(&self) -> Result<Vec<ImageSummary>, EngineError> {
        self.authorize(EngineOperation::ListResources)?;
        self.inner.list_images().await
    }

    async fn inspect_image(&self, id: &ImageId) -> Result<ImageInspect, EngineError> {
        self.authorize(EngineOperation::Inspect)?;
        self.inner.inspect_image(id).await
    }

    async fn image_history(&self, id: &ImageId) -> Result<Vec<ImageLayer>, EngineError> {
        self.authorize(EngineOperation::Inspect)?;
        self.inner.image_history(id).await
    }

    async fn pull_image(&self, image_ref: &str, platform: Option<&str>) -> Result<(), EngineError> {
        self.authorize(EngineOperation::ImagePull)?;
        self.inner.pull_image(image_ref, platform).await
    }

    async fn remove_image(&self, id: &ImageId, force: bool) -> Result<(), EngineError> {
        self.authorize(EngineOperation::ImageRemove)?;
        self.inner.remove_image(id, force).await
    }

    async fn list_volumes(&self) -> Result<Vec<VolumeSummary>, EngineError> {
        self.authorize(EngineOperation::ListResources)?;
        self.inner.list_volumes().await
    }

    async fn create_volume(&self, name: &str, driver: &str) -> Result<VolumeSummary, EngineError> {
        self.authorize(EngineOperation::VolumeCreate)?;
        self.inner.create_volume(name, driver).await
    }

    async fn remove_volume(&self, name: &str, force: bool) -> Result<(), EngineError> {
        self.authorize(EngineOperation::VolumeRemove)?;
        self.inner.remove_volume(name, force).await
    }

    async fn list_networks(&self) -> Result<Vec<NetworkSummary>, EngineError> {
        self.authorize(EngineOperation::ListResources)?;
        self.inner.list_networks().await
    }

    async fn create_network(&self, spec: CreateNetworkSpec) -> Result<NetworkId, EngineError> {
        self.authorize(EngineOperation::NetworkCreate)?;
        self.inner.create_network(spec).await
    }

    async fn connect_network(
        &self,
        network_id: &NetworkId,
        container_id: &ContainerId,
    ) -> Result<(), EngineError> {
        self.authorize(EngineOperation::NetworkConnect)?;
        self.inner.connect_network(network_id, container_id).await
    }

    async fn disconnect_network(
        &self,
        network_id: &NetworkId,
        container_id: &ContainerId,
    ) -> Result<(), EngineError> {
        self.authorize(EngineOperation::NetworkDisconnect)?;
        self.inner
            .disconnect_network(network_id, container_id)
            .await
    }

    async fn remove_network(&self, id: &NetworkId) -> Result<(), EngineError> {
        self.authorize(EngineOperation::NetworkRemove)?;
        self.inner.remove_network(id).await
    }

    async fn disk_usage(&self) -> Result<StorageBreakdown, EngineError> {
        self.authorize(EngineOperation::Inspect)?;
        self.inner.disk_usage().await
    }

    async fn prune_dry_run(&self) -> Result<PruneDryRunPlan, EngineError> {
        self.authorize(EngineOperation::DryRunPrune)?;
        self.inner.prune_dry_run().await
    }

    async fn execute_prune(&self) -> Result<u64, EngineError> {
        self.authorize(EngineOperation::ExecutePrune)?;
        self.inner.execute_prune().await
    }
}

pub fn reconstruct_run_command(inspect: &ContainerInspect, runtime: RuntimeKind) -> String {
    let bin = match runtime {
        RuntimeKind::Docker => "docker",
        RuntimeKind::PodmanRootful | RuntimeKind::PodmanRootless => "podman",
    };
    let mut parts = vec![
        bin.to_string(),
        "run".to_string(),
        "-d".to_string(),
        "--name".to_string(),
        shell_escape(&inspect.summary.name),
    ];

    if !inspect.restart_policy.is_empty() && inspect.restart_policy != "no" {
        parts.push("--restart".to_string());
        parts.push(shell_escape(&inspect.restart_policy));
    }

    for port in &inspect.summary.ports {
        parts.push("-p".to_string());
        let mapping = match &port.host_ip {
            Some(ip) if !ip.is_empty() && ip != "0.0.0.0" => {
                format!(
                    "{ip}:{}:{}/{}",
                    port.host_port, port.container_port, port.protocol
                )
            }
            _ => format!(
                "{}:{}/{}",
                port.host_port, port.container_port, port.protocol
            ),
        };
        parts.push(shell_escape(&mapping));
    }

    for mount in &inspect.mounts {
        parts.push("-v".to_string());
        let spec = if mount.read_only {
            format!("{}:{}:ro", mount.source, mount.destination)
        } else {
            format!("{}:{}", mount.source, mount.destination)
        };
        parts.push(shell_escape(&spec));
    }

    for (key, value) in &inspect.env {
        parts.push("-e".to_string());
        parts.push(shell_escape(&format!("{key}={value}")));
    }

    parts.push(shell_escape(&inspect.summary.image));
    for arg in &inspect.command {
        parts.push(shell_escape(arg));
    }
    parts.join(" ")
}

pub fn ssh_port_forward_command(
    user: &str,
    hostname: &str,
    ssh_port: u16,
    local_port: u16,
    remote_port: u16,
) -> String {
    let target = shell_escape(&format!("{user}@{hostname}"));
    if ssh_port == 22 {
        format!("ssh -N -L 127.0.0.1:{local_port}:127.0.0.1:{remote_port} {target}")
    } else {
        format!("ssh -N -p {ssh_port} -L 127.0.0.1:{local_port}:127.0.0.1:{remote_port} {target}")
    }
}
