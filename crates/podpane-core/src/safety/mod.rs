use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WriteLockMode {
    ReadOnly,
    UnlockedSession,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EngineOperation {
    Ping,
    ListResources,
    Inspect,
    StreamLogs,
    StreamStats,
    StreamEvents,
    Top,
    BrowseVolumeReadOnly,
    ReadRemoteFile,
    DryRunPrune,
    ContainerStart,
    ContainerStop,
    ContainerKill,
    ContainerRestart,
    ContainerRemove,
    ContainerCreate,
    ImagePull,
    ImageRemove,
    ImageTag,
    ImageImport,
    VolumeCreate,
    VolumeRemove,
    VolumeRestore,
    NetworkCreate,
    NetworkRemove,
    NetworkConnect,
    NetworkDisconnect,
    PodControl,
    QuadletSave,
    SystemdControl,
    ComposeDeploy,
    ComposeDown,
    GitPullRebuild,
    SaveRemoteFile,
    SecretMutate,
    ExecutePrune,
}

impl EngineOperation {
    pub const fn is_mutating(self) -> bool {
        match self {
            Self::Ping
            | Self::ListResources
            | Self::Inspect
            | Self::StreamLogs
            | Self::StreamStats
            | Self::StreamEvents
            | Self::Top
            | Self::BrowseVolumeReadOnly
            | Self::ReadRemoteFile
            | Self::DryRunPrune => false,

            Self::ContainerStart
            | Self::ContainerStop
            | Self::ContainerKill
            | Self::ContainerRestart
            | Self::ContainerRemove
            | Self::ContainerCreate
            | Self::ImagePull
            | Self::ImageRemove
            | Self::ImageTag
            | Self::ImageImport
            | Self::VolumeCreate
            | Self::VolumeRemove
            | Self::VolumeRestore
            | Self::NetworkCreate
            | Self::NetworkRemove
            | Self::NetworkConnect
            | Self::NetworkDisconnect
            | Self::PodControl
            | Self::QuadletSave
            | Self::SystemdControl
            | Self::ComposeDeploy
            | Self::ComposeDown
            | Self::GitPullRebuild
            | Self::SaveRemoteFile
            | Self::SecretMutate
            | Self::ExecutePrune => true,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Ping => "ping",
            Self::ListResources => "list resources",
            Self::Inspect => "inspect",
            Self::StreamLogs => "stream logs",
            Self::StreamStats => "stream stats",
            Self::StreamEvents => "stream events",
            Self::Top => "process list",
            Self::BrowseVolumeReadOnly => "browse volume",
            Self::ReadRemoteFile => "read remote file",
            Self::DryRunPrune => "dry-run prune",
            Self::ContainerStart => "start container",
            Self::ContainerStop => "stop container",
            Self::ContainerKill => "kill container",
            Self::ContainerRestart => "restart container",
            Self::ContainerRemove => "remove container",
            Self::ContainerCreate => "create container",
            Self::ImagePull => "pull image",
            Self::ImageRemove => "remove image",
            Self::ImageTag => "tag image",
            Self::ImageImport => "import image",
            Self::VolumeCreate => "create volume",
            Self::VolumeRemove => "remove volume",
            Self::VolumeRestore => "restore volume",
            Self::NetworkCreate => "create network",
            Self::NetworkRemove => "remove network",
            Self::NetworkConnect => "connect network",
            Self::NetworkDisconnect => "disconnect network",
            Self::PodControl => "control pod",
            Self::QuadletSave => "save quadlet unit",
            Self::SystemdControl => "control systemd unit",
            Self::ComposeDeploy => "deploy compose stack",
            Self::ComposeDown => "stop compose stack",
            Self::GitPullRebuild => "git pull and rebuild",
            Self::SaveRemoteFile => "save remote file",
            Self::SecretMutate => "modify secret",
            Self::ExecutePrune => "prune unused resources",
        }
    }
}

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum SafetyError {
    #[error("safe mode blocks '{operation}' while host '{host_alias}' is read-only")]
    WriteLocked {
        host_alias: String,
        operation: &'static str,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WriteLockGuard {
    mode: WriteLockMode,
}

impl WriteLockGuard {
    pub const fn new(mode: WriteLockMode) -> Self {
        Self { mode }
    }

    pub const fn mode(self) -> WriteLockMode {
        self.mode
    }

    pub fn set_mode(&mut self, mode: WriteLockMode) {
        self.mode = mode;
    }

    pub fn authorize(
        self,
        host_alias: &str,
        operation: EngineOperation,
    ) -> Result<(), SafetyError> {
        if self.mode == WriteLockMode::ReadOnly && operation.is_mutating() {
            return Err(SafetyError::WriteLocked {
                host_alias: host_alias.to_string(),
                operation: operation.label(),
            });
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL_READ_ONLY: &[EngineOperation] = &[
        EngineOperation::Ping,
        EngineOperation::ListResources,
        EngineOperation::Inspect,
        EngineOperation::StreamLogs,
        EngineOperation::StreamStats,
        EngineOperation::StreamEvents,
        EngineOperation::Top,
        EngineOperation::BrowseVolumeReadOnly,
        EngineOperation::ReadRemoteFile,
        EngineOperation::DryRunPrune,
    ];

    const ALL_MUTATING: &[EngineOperation] = &[
        EngineOperation::ContainerStart,
        EngineOperation::ContainerStop,
        EngineOperation::ContainerKill,
        EngineOperation::ContainerRestart,
        EngineOperation::ContainerRemove,
        EngineOperation::ContainerCreate,
        EngineOperation::ImagePull,
        EngineOperation::ImageRemove,
        EngineOperation::ImageTag,
        EngineOperation::ImageImport,
        EngineOperation::VolumeCreate,
        EngineOperation::VolumeRemove,
        EngineOperation::VolumeRestore,
        EngineOperation::NetworkCreate,
        EngineOperation::NetworkRemove,
        EngineOperation::NetworkConnect,
        EngineOperation::NetworkDisconnect,
        EngineOperation::PodControl,
        EngineOperation::QuadletSave,
        EngineOperation::SystemdControl,
        EngineOperation::ComposeDeploy,
        EngineOperation::ComposeDown,
        EngineOperation::GitPullRebuild,
        EngineOperation::SaveRemoteFile,
        EngineOperation::SecretMutate,
        EngineOperation::ExecutePrune,
    ];

    #[test]
    fn blocks_all_mutating_operations_when_read_only() {
        let guard = WriteLockGuard::new(WriteLockMode::ReadOnly);

        for op in ALL_READ_ONLY {
            assert!(!op.is_mutating());
            assert!(guard.authorize("prod-sgp-01", *op).is_ok());
        }

        for op in ALL_MUTATING {
            assert!(op.is_mutating());
            let err = guard
                .authorize("prod-sgp-01", *op)
                .expect_err("mutating op must fail in read-only mode");
            assert!(matches!(err, SafetyError::WriteLocked { .. }));
        }
    }

    #[test]
    fn allows_all_operations_when_unlocked() {
        let guard = WriteLockGuard::new(WriteLockMode::UnlockedSession);
        for op in ALL_READ_ONLY.iter().chain(ALL_MUTATING.iter()) {
            assert!(guard.authorize("prod-sgp-01", *op).is_ok());
        }
    }
}
