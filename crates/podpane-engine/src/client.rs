use std::sync::{Arc, RwLock};

use async_trait::async_trait;
use podpane_core::model::{
    ContainerId, ContainerInspect, ContainerMetricsSample, ContainerSummary, EngineEvent, ImageId,
    ImageSummary, NetworkId, NetworkSummary, PruneDryRunPlan, RuntimeKind, StorageBreakdown,
    VolumeSummary,
};
use podpane_core::safety::{EngineOperation, WriteLockGuard, WriteLockMode};

use crate::error::EngineError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PingInfo {
    pub runtime: RuntimeKind,
    pub api_version: Option<String>,
    pub server_header: Option<String>,
    pub rtt_ms: u32,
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

#[async_trait]
pub trait ContainerEngine: Send + Sync + std::fmt::Debug {
    async fn ping(&self) -> Result<PingInfo, EngineError>;
    async fn list_containers(&self, all: bool) -> Result<Vec<ContainerSummary>, EngineError>;
    async fn inspect_container(&self, id: &ContainerId) -> Result<ContainerInspect, EngineError>;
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
    async fn stream_events(&self, limit: Option<usize>) -> Result<Vec<EngineEvent>, EngineError>;
    async fn list_images(&self) -> Result<Vec<ImageSummary>, EngineError>;
    async fn remove_image(&self, id: &ImageId, force: bool) -> Result<(), EngineError>;
    async fn list_volumes(&self) -> Result<Vec<VolumeSummary>, EngineError>;
    async fn remove_volume(&self, name: &str, force: bool) -> Result<(), EngineError>;
    async fn list_networks(&self) -> Result<Vec<NetworkSummary>, EngineError>;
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

    async fn list_containers(&self, all: bool) -> Result<Vec<ContainerSummary>, EngineError> {
        self.authorize(EngineOperation::ListResources)?;
        self.inner.list_containers(all).await
    }

    async fn inspect_container(&self, id: &ContainerId) -> Result<ContainerInspect, EngineError> {
        self.authorize(EngineOperation::Inspect)?;
        self.inner.inspect_container(id).await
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
    ) -> Result<(), EngineError> {
        self.authorize(EngineOperation::ContainerRemove)?;
        self.inner.remove_container(id, force, volumes).await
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

    async fn stream_events(&self, limit: Option<usize>) -> Result<Vec<EngineEvent>, EngineError> {
        self.authorize(EngineOperation::StreamEvents)?;
        self.inner.stream_events(limit).await
    }

    async fn list_images(&self) -> Result<Vec<ImageSummary>, EngineError> {
        self.authorize(EngineOperation::ListResources)?;
        self.inner.list_images().await
    }

    async fn remove_image(&self, id: &ImageId, force: bool) -> Result<(), EngineError> {
        self.authorize(EngineOperation::ImageRemove)?;
        self.inner.remove_image(id, force).await
    }

    async fn list_volumes(&self) -> Result<Vec<VolumeSummary>, EngineError> {
        self.authorize(EngineOperation::ListResources)?;
        self.inner.list_volumes().await
    }

    async fn remove_volume(&self, name: &str, force: bool) -> Result<(), EngineError> {
        self.authorize(EngineOperation::VolumeRemove)?;
        self.inner.remove_volume(name, force).await
    }

    async fn list_networks(&self) -> Result<Vec<NetworkSummary>, EngineError> {
        self.authorize(EngineOperation::ListResources)?;
        self.inner.list_networks().await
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
