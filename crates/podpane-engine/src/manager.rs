use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Instant;

use futures_util::future::join_all;
use podpane_core::model::{
    ContainerId, ContainerInspect, ContainerState, ContainerSummary, DiagnosticError,
    DiskUsageCategory, EngineEvent, HostId, HostProfile, HostStatus, HostTelemetry, HostTransport,
    ImageId, ImageInspect, ImageLayer, ImageSummary, LingerStatus, NetworkId, NetworkSummary,
    PodId, PodSummary, ProcessEntry, QuadletUnit, RuntimeKind, SshAuthMethod, StorageBreakdown,
    VolumeSummary, WritableDiffEntry,
};
use podpane_core::safety::{EngineOperation, WriteLockGuard, WriteLockMode};
use podpane_platform::keyring::{
    CredentialStore, NativeKeyringStore, ssh_passphrase_account, ssh_password_account,
};
use podpane_platform::ssh::{expand_tilde_path, shell_escape};
use podpane_platform::wsl::{
    WslState, distro_state, probe_wsl_systemd_and_sockets, start_distro, stop_distro,
};
use tokio::runtime::{Builder, Runtime};

use crate::client::{ContainerEngine, CreateNetworkSpec, ExecResult, GuardedEngine, LogOptions};
use crate::doctor::diagnose_error;
use crate::error::EngineError;
use crate::host_fs::{
    HostDirectoryListing, HostStackWorkspace, LinuxHostMetricsSample, browse_local_directory,
    build_browse_dir_script, build_create_stack_script, build_linux_host_metrics_script,
    build_load_workspace_script, build_write_file_script, cpu_percent_from_ticks,
    create_local_stack_directory, load_local_stack_workspace, parse_browse_dir_output,
    parse_linux_host_metrics_output, parse_load_workspace_output, posix_join,
    validate_host_dir_path, write_local_stack_file,
};
use crate::http_engine::HttpEngineClient;
use crate::podman::{CreatePodSpec, PodAction, PodmanEngine};
use crate::pty::SessionMultiplexer;
use crate::ssh::known_hosts::{default_known_hosts_path, trust_and_save_host_key};
use crate::ssh::session::{
    SshConnectConfig, SshJumpTarget, SshReconnectPolicy, SshRuntimeCredentials, SshSession,
};
use crate::ssh::sftp::{
    browse_sftp_directory, create_sftp_stack_directory, load_sftp_stack_workspace, mkdir_sftp,
    write_sftp_stack_file,
};
use crate::ssh::tunnel::{ActiveTunnelInfo, PortForwardSpec, TunnelRegistry};
use crate::terminal::{TerminalLaunchSpec, TerminalRegistry, TerminalScreenSnapshot};
use crate::transport::{
    SshSocketConnector, WslRelayConnector,
    ssh::{RemoteSocketProbe, probe_remote_socket},
};
use crate::updater::{GITHUB_RELEASES_LATEST_URL, UpdateCheckOutcome, fetch_latest_release};

#[derive(Debug, Clone)]
pub struct HostSnapshot {
    pub host_id: HostId,
    pub status: HostStatus,
    pub runtime: RuntimeKind,
    pub runtime_version: Option<String>,
    pub containers: Vec<ContainerSummary>,
    pub images: Vec<ImageSummary>,
    pub volumes: Vec<VolumeSummary>,
    pub networks: Vec<NetworkSummary>,
    pub pods: Vec<PodSummary>,
    pub quadlets: Vec<QuadletUnit>,
    pub linger_status: LingerStatus,
    pub telemetry: HostTelemetry,
    pub storage_breakdown: StorageBreakdown,
    pub top_processes: Vec<ProcessEntry>,
    pub engine_events: Vec<EngineEvent>,
    pub diagnostic: Option<DiagnosticError>,
    pub resolved_socket_path: Option<String>,
}

pub trait EngineBackend: ContainerEngine + PodmanEngine {}
impl<T: ContainerEngine + PodmanEngine> EngineBackend for T {}

#[derive(Debug, Clone)]
pub struct HostKeyPromptInfo {
    pub host: String,
    pub port: u16,
    pub algorithm: String,
    pub actual_fingerprint: String,
    pub key_blob_base64: String,
    pub expected_fingerprint: Option<String>,
    pub known_hosts_line: Option<usize>,
    pub is_mismatch: bool,
}

#[derive(Debug, Clone)]
struct HostMetricCursor {
    sampled_at: Instant,
    cpu_ticks: Option<(u64, u64)>,
    net_rx_bytes: u64,
    net_tx_bytes: u64,
    container_cpu_ns: HashMap<String, (u64, u64)>,
}

#[derive(Debug)]
pub struct EngineManager {
    runtime: Runtime,
    locks: Mutex<HashMap<HostId, Arc<RwLock<WriteLockMode>>>>,
    cached_engines: tokio::sync::Mutex<HashMap<HostId, Arc<dyn EngineBackend>>>,
    ssh_sessions: tokio::sync::Mutex<HashMap<HostId, Arc<SshSession>>>,
    ephemeral_ssh_creds: Mutex<HashMap<HostId, SshRuntimeCredentials>>,
    resolved_wsl_sockets: Mutex<HashMap<HostId, (String, RuntimeKind)>>,
    resolved_ssh_sockets: Mutex<HashMap<HostId, (String, RuntimeKind)>>,
    metric_cursors: Mutex<HashMap<HostId, HostMetricCursor>>,
    pub tunnels: tokio::sync::Mutex<TunnelRegistry>,
    pub multiplexer: Mutex<SessionMultiplexer>,
    pub terminals: TerminalRegistry,
    pub lock_on_host_switch: bool,
    pub op_timeout_secs: u64,
}

impl EngineManager {
    pub fn new() -> Result<Self, EngineError> {
        let runtime = Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("podpane-engine")
            .enable_all()
            .build()
            .map_err(|e| EngineError::Transport(format!("failed to start tokio runtime: {e}")))?;

        Ok(Self {
            runtime,
            locks: Mutex::new(HashMap::new()),
            cached_engines: tokio::sync::Mutex::new(HashMap::new()),
            ssh_sessions: tokio::sync::Mutex::new(HashMap::new()),
            ephemeral_ssh_creds: Mutex::new(HashMap::new()),
            resolved_wsl_sockets: Mutex::new(HashMap::new()),
            resolved_ssh_sockets: Mutex::new(HashMap::new()),
            metric_cursors: Mutex::new(HashMap::new()),
            tunnels: tokio::sync::Mutex::new(TunnelRegistry::new()),
            multiplexer: Mutex::new(SessionMultiplexer::default()),
            terminals: TerminalRegistry::new(),
            lock_on_host_switch: true,
            op_timeout_secs: 10,
        })
    }

    pub fn write_lock_for_host(&self, profile: &HostProfile) -> Arc<RwLock<WriteLockMode>> {
        let default_mode = if profile.safe_mode_default || profile.is_remote_ssh() {
            WriteLockMode::ReadOnly
        } else {
            WriteLockMode::UnlockedSession
        };

        if let Ok(mut guard) = self.locks.lock() {
            return Arc::clone(
                guard
                    .entry(profile.id.clone())
                    .or_insert_with(|| Arc::new(RwLock::new(default_mode))),
            );
        }
        Arc::new(RwLock::new(default_mode))
    }

    pub fn on_host_switch(&self, profile: &HostProfile) -> WriteLockMode {
        let lock = self.write_lock_for_host(profile);
        let next_mode =
            if (profile.is_remote_ssh() && self.lock_on_host_switch) || profile.safe_mode_default {
                WriteLockMode::ReadOnly
            } else {
                lock.read().map(|g| *g).unwrap_or(WriteLockMode::ReadOnly)
            };
        if let Ok(mut g) = lock.write() {
            *g = next_mode;
        }
        next_mode
    }

    pub fn set_write_lock_mode(&self, profile: &HostProfile, mode: WriteLockMode) {
        let lock = self.write_lock_for_host(profile);
        if let Ok(mut g) = lock.write() {
            *g = mode;
        }
    }

    pub fn probe_and_snapshot(&self, profile: &HostProfile) -> HostSnapshot {
        let lock = self.write_lock_for_host(profile);
        let profile = profile.clone();
        let timeout_secs = match &profile.transport {
            HostTransport::WslDistro { .. } | HostTransport::RemoteSsh { .. } => {
                self.op_timeout_secs.max(30)
            }
            _ => self.op_timeout_secs.max(10),
        };
        tracing::info!(
            host_id = %profile.id.as_str(),
            host = %profile.label,
            timeout_secs,
            "probing host snapshot"
        );
        self.runtime.block_on(async move {
            match tokio::time::timeout(
                std::time::Duration::from_secs(timeout_secs),
                self.probe_and_snapshot_async(&profile, lock),
            )
            .await
            {
                Ok(snapshot) => snapshot,
                Err(_) => {
                    tracing::warn!(
                        host_id = %profile.id.as_str(),
                        host = %profile.label,
                        timeout_secs,
                        "host probe timed out"
                    );
                    let endpoint = endpoint_string(&profile.transport);
                    let ssh_user = match &profile.transport {
                        HostTransport::RemoteSsh { user, .. } => Some(user.as_str()),
                        _ => None,
                    };
                    let diag = diagnose_error(
                        &profile.label,
                        &endpoint,
                        &format!(
                            "Engine connection timed out after {timeout_secs}s; check daemon socket, WSL distro, or SSH host reachability."
                        ),
                        None,
                        ssh_user,
                    );
                    HostSnapshot {
                        host_id: profile.id.clone(),
                        status: HostStatus::Error(diag.clone()),
                        runtime: profile.runtime,
                        runtime_version: profile.runtime_version.clone(),
                        containers: Vec::new(),
                        images: Vec::new(),
                        volumes: Vec::new(),
                        networks: Vec::new(),
                        pods: Vec::new(),
                        quadlets: Vec::new(),
                        linger_status: LingerStatus::Unknown,
                        telemetry: HostTelemetry::default(),
                        storage_breakdown: StorageBreakdown::default(),
                        top_processes: Vec::new(),
                        engine_events: Vec::new(),
                        diagnostic: Some(diag),
                        resolved_socket_path: None,
                    }
                }
            }
        })
    }

    pub fn fetch_container_logs(
        &self,
        profile: &HostProfile,
        container_id: &ContainerId,
        tail: usize,
    ) -> Result<Vec<String>, EngineError> {
        let lock = self.write_lock_for_host(profile);
        let profile = profile.clone();
        let container_id = container_id.clone();
        let timeout_secs = self.op_timeout_secs.max(3);
        self.runtime.block_on(async move {
            tokio::time::timeout(std::time::Duration::from_secs(timeout_secs), async move {
                let engine = self.build_guarded_engine(&profile, lock).await?;
                engine
                    .container_logs(
                        &container_id,
                        LogOptions {
                            tail,
                            timestamps: true,
                            follow: false,
                        },
                    )
                    .await
            })
            .await
            .map_err(|_| {
                EngineError::Transport(format!(
                    "Log fetch timed out after {timeout_secs}s; check engine socket or SSH host reachability."
                ))
            })?
        })
    }

    pub fn run_engine_op<T, F, Fut>(&self, profile: &HostProfile, op: F) -> Result<T, EngineError>
    where
        F: FnOnce(Arc<dyn EngineBackend>) -> Fut + Send,
        Fut: std::future::Future<Output = Result<T, EngineError>> + Send,
        T: Send,
    {
        let lock = self.write_lock_for_host(profile);
        let profile = profile.clone();
        let timeout_secs = self.op_timeout_secs.max(3);
        self.runtime.block_on(async move {
            tokio::time::timeout(std::time::Duration::from_secs(timeout_secs), async move {
                let engine = self.build_guarded_engine(&profile, lock).await?;
                op(engine).await
            })
            .await
            .map_err(|_| {
                EngineError::Transport(format!(
                    "Engine operation timed out after {timeout_secs}s; check daemon socket, WSL distro, or SSH host reachability."
                ))
            })?
        })
    }

    pub fn create_pod(
        &self,
        profile: &HostProfile,
        spec: CreatePodSpec,
    ) -> Result<PodId, EngineError> {
        self.run_engine_op(profile, move |e| async move { e.create_pod(spec).await })
    }

    pub fn pod_action(
        &self,
        profile: &HostProfile,
        id: &PodId,
        action: PodAction,
    ) -> Result<(), EngineError> {
        let id = id.clone();
        self.run_engine_op(
            profile,
            move |e| async move { e.pod_action(&id, action).await },
        )
    }

    pub fn remove_pod(
        &self,
        profile: &HostProfile,
        id: &PodId,
        force: bool,
    ) -> Result<(), EngineError> {
        let id = id.clone();
        self.run_engine_op(
            profile,
            move |e| async move { e.remove_pod(&id, force).await },
        )
    }

    pub fn generate_kube_yaml(
        &self,
        profile: &HostProfile,
        id: &PodId,
    ) -> Result<String, EngineError> {
        let id = id.clone();
        self.run_engine_op(
            profile,
            move |e| async move { e.generate_kube_yaml(&id).await },
        )
    }

    pub fn play_kube_yaml(
        &self,
        profile: &HostProfile,
        yaml: &str,
        replace: bool,
        start: bool,
    ) -> Result<String, EngineError> {
        let yaml = yaml.to_string();
        self.run_engine_op(profile, move |e| async move {
            e.play_kube_yaml(&yaml, replace, start).await
        })
    }

    pub fn start_container(
        &self,
        profile: &HostProfile,
        id: &ContainerId,
    ) -> Result<(), EngineError> {
        let id = id.clone();
        self.run_engine_op(
            profile,
            move |e| async move { e.start_container(&id).await },
        )
    }

    pub fn stop_container(
        &self,
        profile: &HostProfile,
        id: &ContainerId,
    ) -> Result<(), EngineError> {
        let id = id.clone();
        self.run_engine_op(profile, move |e| async move {
            e.stop_container(&id, Some(10)).await
        })
    }

    pub fn restart_container(
        &self,
        profile: &HostProfile,
        id: &ContainerId,
    ) -> Result<(), EngineError> {
        let id = id.clone();
        self.run_engine_op(
            profile,
            move |e| async move { e.restart_container(&id).await },
        )
    }

    pub fn remove_container(
        &self,
        profile: &HostProfile,
        id: &ContainerId,
        force: bool,
        depend: bool,
    ) -> Result<(), EngineError> {
        let id = id.clone();
        self.run_engine_op(profile, move |e| async move {
            e.remove_container(&id, force, false, depend).await
        })
    }

    pub fn inspect_container(
        &self,
        profile: &HostProfile,
        id: &ContainerId,
    ) -> Result<ContainerInspect, EngineError> {
        let id = id.clone();
        self.run_engine_op(
            profile,
            move |e| async move { e.inspect_container(&id).await },
        )
    }

    pub fn container_changes(
        &self,
        profile: &HostProfile,
        id: &ContainerId,
    ) -> Result<Vec<WritableDiffEntry>, EngineError> {
        let id = id.clone();
        self.run_engine_op(
            profile,
            move |e| async move { e.container_changes(&id).await },
        )
    }

    pub fn pull_image(
        &self,
        profile: &HostProfile,
        image_ref: &str,
        platform: Option<&str>,
    ) -> Result<(), EngineError> {
        let image_ref = image_ref.to_string();
        let platform = platform.map(str::to_string);
        self.run_engine_op(profile, move |e| async move {
            e.pull_image(&image_ref, platform.as_deref()).await
        })
    }

    pub fn inspect_image(
        &self,
        profile: &HostProfile,
        id: &ImageId,
    ) -> Result<(ImageInspect, Vec<ImageLayer>), EngineError> {
        let id = id.clone();
        self.run_engine_op(profile, move |e| async move {
            let inspect = e.inspect_image(&id).await?;
            let layers = e.image_history(&id).await.unwrap_or_default();
            Ok((inspect, layers))
        })
    }

    pub fn remove_image(
        &self,
        profile: &HostProfile,
        id: &ImageId,
        force: bool,
    ) -> Result<(), EngineError> {
        let id = id.clone();
        self.run_engine_op(
            profile,
            move |e| async move { e.remove_image(&id, force).await },
        )
    }

    pub fn create_volume(
        &self,
        profile: &HostProfile,
        name: &str,
        driver: &str,
    ) -> Result<VolumeSummary, EngineError> {
        let name = name.to_string();
        let driver = driver.to_string();
        self.run_engine_op(profile, move |e| async move {
            e.create_volume(&name, &driver).await
        })
    }

    pub fn remove_volume(
        &self,
        profile: &HostProfile,
        name: &str,
        force: bool,
    ) -> Result<(), EngineError> {
        let name = name.to_string();
        self.run_engine_op(profile, move |e| async move {
            e.remove_volume(&name, force).await
        })
    }

    pub fn create_network(
        &self,
        profile: &HostProfile,
        spec: CreateNetworkSpec,
    ) -> Result<NetworkId, EngineError> {
        self.run_engine_op(
            profile,
            move |e| async move { e.create_network(spec).await },
        )
    }

    pub fn remove_network(&self, profile: &HostProfile, id: &NetworkId) -> Result<(), EngineError> {
        let id = id.clone();
        self.run_engine_op(profile, move |e| async move { e.remove_network(&id).await })
    }

    pub fn connect_network(
        &self,
        profile: &HostProfile,
        network_id: &NetworkId,
        container_id: &ContainerId,
    ) -> Result<(), EngineError> {
        let nid = network_id.clone();
        let cid = container_id.clone();
        self.run_engine_op(profile, move |e| async move {
            e.connect_network(&nid, &cid).await
        })
    }

    pub fn disconnect_network(
        &self,
        profile: &HostProfile,
        network_id: &NetworkId,
        container_id: &ContainerId,
    ) -> Result<(), EngineError> {
        let nid = network_id.clone();
        let cid = container_id.clone();
        self.run_engine_op(profile, move |e| async move {
            e.disconnect_network(&nid, &cid).await
        })
    }

    pub fn start_wsl_distro(&self, distro: &str) -> Result<(), Box<DiagnosticError>> {
        start_distro(distro).map_err(|e| {
            Box::new(diagnose_error(
                distro,
                &format!("wsl://{distro}"),
                &e.to_string(),
                None,
                None,
            ))
        })
    }

    pub fn stop_wsl_distro(&self, distro: &str) -> Result<(), Box<DiagnosticError>> {
        self.close_all_ptys();
        stop_distro(distro).map_err(|e| {
            Box::new(diagnose_error(
                distro,
                &format!("wsl://{distro}"),
                &e.to_string(),
                None,
                None,
            ))
        })
    }

    pub fn reset_host_connection(&self, host_id: &HostId) {
        self.runtime.block_on(async {
            self.cached_engines.lock().await.remove(host_id);
            self.ssh_sessions.lock().await.remove(host_id);
            self.tunnels.lock().await.stop_all_for_host(host_id);
        });
        if let Ok(mut guard) = self.resolved_wsl_sockets.lock() {
            guard.remove(host_id);
        }
        if let Ok(mut guard) = self.resolved_ssh_sockets.lock() {
            guard.remove(host_id);
        }
        if let Ok(mut guard) = self.metric_cursors.lock() {
            guard.remove(host_id);
        }
    }

    pub fn disconnect_host(&self, profile: &HostProfile) -> Result<(), Box<DiagnosticError>> {
        let host_id = profile.id.clone();
        match &profile.transport {
            HostTransport::WslDistro { distro_name, .. } => {
                self.stop_wsl_distro(distro_name)?;
                self.reset_host_connection(&host_id);
            }
            HostTransport::RemoteSsh { .. } => {
                self.reset_host_connection(&host_id);
            }
            _ => {}
        }
        Ok(())
    }

    pub fn remove_host_resources(&self, host_id: &HostId) {
        let host_for_tunnels = host_id.clone();
        self.runtime.block_on(async {
            self.cached_engines.lock().await.remove(host_id);
            self.ssh_sessions.lock().await.remove(host_id);
            self.tunnels
                .lock()
                .await
                .stop_all_for_host(&host_for_tunnels);
        });
        if let Ok(mut guard) = self.ephemeral_ssh_creds.lock() {
            guard.remove(host_id);
        }
        if let Ok(mut guard) = self.resolved_wsl_sockets.lock() {
            guard.remove(host_id);
        }
        if let Ok(mut guard) = self.resolved_ssh_sockets.lock() {
            guard.remove(host_id);
        }
        if let Ok(mut guard) = self.locks.lock() {
            guard.remove(host_id);
        }
        if let Ok(mut guard) = self.metric_cursors.lock() {
            guard.remove(host_id);
        }
    }

    pub fn set_ssh_credentials(
        &self,
        host_id: &HostId,
        host_alias: &str,
        identity_file: Option<&Path>,
        creds: SshRuntimeCredentials,
        persist_keyring: bool,
    ) -> Result<(), EngineError> {
        self.runtime.block_on(async {
            self.cached_engines.lock().await.remove(host_id);
            self.ssh_sessions.lock().await.remove(host_id);
        });

        if persist_keyring {
            let store = NativeKeyringStore::new();
            if let Some(pp) = creds.passphrase.as_ref().filter(|s| !s.is_empty())
                && let Some(id_path) = identity_file
            {
                let expanded = expand_tilde_path(&id_path.to_string_lossy());
                store
                    .set_secret(
                        &ssh_passphrase_account(&format!("passphrase:{}", expanded.display())),
                        pp.as_str(),
                    )
                    .map_err(|e| EngineError::AuthFailed(format!("OS Keychain error: {e}")))?;
            }
            if let Some(pw) = creds.password.as_ref().filter(|s| !s.is_empty()) {
                store
                    .set_secret(&ssh_password_account(host_alias), pw.as_str())
                    .map_err(|e| EngineError::AuthFailed(format!("OS Keychain error: {e}")))?;
            }
            if let Ok(mut guard) = self.ephemeral_ssh_creds.lock() {
                guard.remove(host_id);
            }
        } else {
            // Never leave a previously remembered password behind: otherwise a
            // host that requires a password would silently auto-connect later.
            let store = NativeKeyringStore::new();
            store
                .delete_secret(&ssh_password_account(host_alias))
                .map_err(|e| {
                    EngineError::AuthFailed(format!("could not clear remembered SSH password: {e}"))
                })?;
            if let Some(id_path) = identity_file {
                let expanded = expand_tilde_path(&id_path.to_string_lossy());
                store
                    .delete_secret(&ssh_passphrase_account(&format!(
                        "passphrase:{}",
                        expanded.display()
                    )))
                    .map_err(|e| {
                        EngineError::AuthFailed(format!(
                            "could not clear remembered SSH key passphrase: {e}"
                        ))
                    })?;
            }
            if let Ok(mut guard) = self.ephemeral_ssh_creds.lock() {
                guard.insert(host_id.clone(), creds);
            }
        }

        Ok(())
    }

    pub fn has_ephemeral_credentials(&self, host_id: &HostId) -> bool {
        self.ephemeral_ssh_creds
            .lock()
            .map(|guard| guard.contains_key(host_id))
            .unwrap_or(false)
    }

    pub fn ssh_password_available(&self, host_id: &HostId, host_alias: &str) -> bool {
        let ephemeral_has_password = self
            .ephemeral_ssh_creds
            .lock()
            .ok()
            .and_then(|guard| guard.get(host_id).and_then(|creds| creds.password.clone()))
            .is_some_and(|pw| !pw.is_empty());
        if ephemeral_has_password {
            return true;
        }
        NativeKeyringStore::new()
            .get_secret(&ssh_password_account(host_alias))
            .ok()
            .flatten()
            .is_some_and(|secret| !secret.is_empty())
    }

    pub fn forget_remembered_ssh_password(&self, host_alias: &str) {
        let _ = NativeKeyringStore::new().delete_secret(&ssh_password_account(host_alias));
    }

    pub fn forget_remembered_ssh_passphrase(&self, identity_file: &Path) {
        let expanded = expand_tilde_path(&identity_file.to_string_lossy());
        let _ = NativeKeyringStore::new().delete_secret(&ssh_passphrase_account(&format!(
            "passphrase:{}",
            expanded.display()
        )));
    }

    pub fn test_ssh_connection(&self, profile: &HostProfile) -> Result<u32, EngineError> {
        self.test_ssh_connection_with_creds(profile, SshRuntimeCredentials::default())
    }

    pub fn test_ssh_connection_with_creds(
        &self,
        profile: &HostProfile,
        creds: SshRuntimeCredentials,
    ) -> Result<u32, EngineError> {
        let HostTransport::RemoteSsh {
            alias,
            hostname,
            port,
            user,
            auth_method,
            identity_file,
            proxy_jump,
            socket_path,
        } = &profile.transport
        else {
            return Err(EngineError::Transport(
                "test_ssh_connection requires RemoteSsh transport".to_string(),
            ));
        };

        let cfg = build_ssh_connect_config(
            alias,
            hostname,
            *port,
            user,
            creds.method,
            identity_file.as_deref(),
            proxy_jump.as_deref(),
        );
        let _ = auth_method;
        let explicit_socket = socket_path.clone();
        let runtime_kind = profile.runtime;
        let ssh_user = user.clone();
        let host_label = profile.label.clone();
        let timeout_secs = self.op_timeout_secs.max(30);

        self.runtime.block_on(async move {
            tokio::time::timeout(std::time::Duration::from_secs(timeout_secs), async move {
                let keyring = NativeKeyringStore::new();
                let session =
                    Arc::new(SshSession::connect(cfg, Some(&keyring), Some(creds)).await?);
                let (remote_sock, effective_rt) = match explicit_socket {
                    Some(sock) => (sock, runtime_kind),
                    None => match probe_remote_socket(&session).await {
                        RemoteSocketProbe::Accessible { path, runtime } => (path, runtime),
                        RemoteSocketProbe::PermissionDenied { path, .. } => {
                            return Err(EngineError::Transport(format!(
                                "Permission denied accessing {path} on remote host (add user '{ssh_user}' to docker group: sudo usermod -aG docker {ssh_user})"
                            )));
                        }
                        RemoteSocketProbe::NotFound => {
                            ("/var/run/docker.sock".to_string(), runtime_kind)
                        }
                    },
                };
                tracing::info!(host = %host_label, socket = %remote_sock, runtime = ?effective_rt, "testing SSH engine socket");
                let prefer_podman = !matches!(effective_rt, RuntimeKind::Docker);
                let connector = SshSocketConnector::new(session, remote_sock, prefer_podman);
                let http = HttpEngineClient::new(connector, effective_rt);
                let ping = http.ping().await?;
                Ok(ping.rtt_ms)
            })
            .await
            .map_err(|_| {
                EngineError::Ssh(format!(
                    "SSH connection test timed out after {timeout_secs}s"
                ))
            })?
        })
    }

    pub fn exec_host_command(
        &self,
        profile: &HostProfile,
        command: &str,
    ) -> Result<ExecResult, EngineError> {
        let timeout_secs = self.op_timeout_secs.max(15);
        self.exec_host_command_with_timeout(profile, command, timeout_secs)
    }

    pub fn exec_host_command_with_timeout(
        &self,
        profile: &HostProfile,
        command: &str,
        timeout_secs: u64,
    ) -> Result<ExecResult, EngineError> {
        let profile = profile.clone();
        let cmd = command.to_string();
        let timeout_secs = timeout_secs.max(3);
        self.runtime.block_on(async move {
            tokio::time::timeout(std::time::Duration::from_secs(timeout_secs), async move {
                match &profile.transport {
                    HostTransport::WslDistro { distro_name, .. } => {
                        use tokio::io::AsyncWriteExt as _;

                        let mut child = tokio::process::Command::new("wsl.exe");
                        #[cfg(windows)]
                        child.creation_flags(0x0800_0000);
                        let mut spawned = child
                            .args(["-d", distro_name, "-e", "sh", "-s"])
                            .stdin(std::process::Stdio::piped())
                            .stdout(std::process::Stdio::piped())
                            .stderr(std::process::Stdio::piped())
                            .spawn()
                            .map_err(|e| {
                                EngineError::Transport(format!("failed to run wsl command: {e}"))
                            })?;
                        if let Some(mut stdin) = spawned.stdin.take() {
                            let clean = cmd.replace('\r', "");
                            let _ = stdin.write_all(clean.as_bytes()).await;
                            if !clean.ends_with('\n') {
                                let _ = stdin.write_all(b"\n").await;
                            }
                        }
                        let out = spawned.wait_with_output().await.map_err(|e| {
                            EngineError::Transport(format!("failed to read wsl output: {e}"))
                        })?;
                        Ok(output_to_exec_result(out))
                    }
                    HostTransport::RemoteSsh { .. } => {
                        let session = {
                            let guard = self.ssh_sessions.lock().await;
                            guard.get(&profile.id).cloned()
                        }
                        .ok_or_else(|| {
                            EngineError::Ssh(
                                "SSH session is not connected yet; retry host connection first"
                                    .to_string(),
                            )
                        })?;
                        session.exec_command(&cmd).await
                    }
                    #[cfg(unix)]
                    HostTransport::LocalUnixSocket { .. } => {
                        let out = tokio::process::Command::new("sh")
                            .args(["-lc", &cmd])
                            .output()
                            .await
                            .map_err(|e| {
                                EngineError::Transport(format!("failed to run local command: {e}"))
                            })?;
                        Ok(output_to_exec_result(out))
                    }
                    #[cfg(windows)]
                    HostTransport::WindowsNamedPipe { .. } => {
                        let mut proc = tokio::process::Command::new("cmd.exe");
                        proc.creation_flags(0x0800_0000);
                        let out = proc.args(["/C", &cmd]).output().await.map_err(|e| {
                            EngineError::Transport(format!("failed to run local command: {e}"))
                        })?;
                        Ok(output_to_exec_result(out))
                    }
                    #[allow(unreachable_patterns)]
                    _ => Err(EngineError::Transport(
                        "command execution unavailable for this transport".to_string(),
                    )),
                }
            })
            .await
            .map_err(|_| {
                EngineError::Transport(format!("Command timed out after {timeout_secs}s"))
            })?
        })
    }

    pub fn exec_container_command(
        &self,
        profile: &HostProfile,
        container_id: &str,
        cwd: Option<&str>,
        command: &str,
    ) -> Result<(ExecResult, Option<String>), EngineError> {
        let cmd = build_container_exec_shell_cmd(profile.runtime, container_id, cwd, command);
        let mut res = self.exec_host_command_with_timeout(profile, &cmd, 60)?;
        let next_cwd = extract_pwd_sentinel(&mut res.stdout);
        Ok((res, next_cwd))
    }

    pub fn exec_host_shell_command(
        &self,
        profile: &HostProfile,
        cwd: Option<&str>,
        command: &str,
    ) -> Result<(ExecResult, Option<String>), EngineError> {
        let cmd = build_host_shell_cmd(cwd, command);
        let mut res = self.exec_host_command_with_timeout(profile, &cmd, 60)?;
        let next_cwd = extract_pwd_sentinel(&mut res.stdout);
        Ok((res, next_cwd))
    }

    pub fn open_external_terminal(
        &self,
        profile: &HostProfile,
        container_id: Option<&str>,
    ) -> Result<(), EngineError> {
        open_external_terminal_for_host(profile, container_id)
    }

    pub fn open_pty_terminal(
        &self,
        slug: &str,
        profile: &HostProfile,
        spec: &TerminalLaunchSpec,
        cols: u16,
        rows: u16,
    ) -> Result<TerminalScreenSnapshot, EngineError> {
        if let HostTransport::RemoteSsh { .. } = &profile.transport {
            let ssh_session = self.runtime.block_on(self.get_or_connect_ssh(profile))?;
            return self.terminals.open_ssh(
                &self.runtime,
                slug,
                ssh_session,
                profile.runtime,
                spec,
                (cols, rows),
            );
        }
        self.terminals.open_local(slug, profile, spec, cols, rows)
    }

    pub fn write_pty_bytes(&self, slug: &str, bytes: &[u8]) -> Result<(), EngineError> {
        self.terminals.write_bytes(slug, bytes)
    }

    pub fn resize_pty(&self, slug: &str, cols: u16, rows: u16) -> Result<(), EngineError> {
        self.terminals.resize(slug, cols, rows)
    }

    pub fn poll_pty_snapshot(&self, slug: &str) -> Option<TerminalScreenSnapshot> {
        self.terminals.snapshot(slug)
    }

    pub fn close_pty(&self, slug: &str) {
        self.terminals.close(slug);
    }

    pub fn close_all_ptys(&self) {
        self.terminals.close_all();
    }

    pub fn save_trusted_host_key(
        &self,
        host: &str,
        port: u16,
        algorithm: &str,
        key_blob_base64: &str,
    ) -> Result<PathBuf, EngineError> {
        let path = default_known_hosts_path().ok_or_else(|| {
            EngineError::Ssh("unable to resolve default ~/.ssh/known_hosts path".into())
        })?;
        trust_and_save_host_key(&path, host, port, algorithm, key_blob_base64)?;
        Ok(path)
    }

    pub fn check_latest_release(&self) -> Result<UpdateCheckOutcome, EngineError> {
        self.runtime.block_on(fetch_latest_release(
            GITHUB_RELEASES_LATEST_URL,
            podpane_core::APP_VERSION,
        ))
    }

    async fn exec_posix_script_async(
        &self,
        profile: &HostProfile,
        script: &str,
    ) -> Result<ExecResult, EngineError> {
        match &profile.transport {
            HostTransport::WslDistro { distro_name, .. } => {
                use tokio::io::AsyncWriteExt as _;

                let mut child = tokio::process::Command::new("wsl.exe");
                #[cfg(windows)]
                child.creation_flags(0x0800_0000);
                let mut spawned = child
                    .args(["-d", distro_name, "-e", "sh", "-s"])
                    .stdin(std::process::Stdio::piped())
                    .stdout(std::process::Stdio::piped())
                    .stderr(std::process::Stdio::piped())
                    .spawn()
                    .map_err(|e| {
                        EngineError::Transport(format!("failed to run wsl script: {e}"))
                    })?;
                if let Some(mut stdin) = spawned.stdin.take() {
                    let clean = script.replace('\r', "");
                    let _ = stdin.write_all(clean.as_bytes()).await;
                    if !clean.ends_with('\n') {
                        let _ = stdin.write_all(b"\n").await;
                    }
                }
                let out = spawned.wait_with_output().await.map_err(|e| {
                    EngineError::Transport(format!("failed to read wsl output: {e}"))
                })?;
                Ok(output_to_exec_result(out))
            }
            HostTransport::RemoteSsh { .. } => {
                let session = self.get_or_connect_ssh(profile).await?;
                let wrapped = format!("sh -c {}", shell_escape(script));
                session.exec_command(&wrapped).await
            }
            #[cfg(unix)]
            HostTransport::LocalUnixSocket { .. } => {
                use tokio::io::AsyncWriteExt as _;

                let mut spawned = tokio::process::Command::new("sh")
                    .arg("-s")
                    .stdin(std::process::Stdio::piped())
                    .stdout(std::process::Stdio::piped())
                    .stderr(std::process::Stdio::piped())
                    .spawn()
                    .map_err(|e| {
                        EngineError::Transport(format!("failed to run local shell script: {e}"))
                    })?;
                if let Some(mut stdin) = spawned.stdin.take() {
                    let _ = stdin.write_all(script.as_bytes()).await;
                    let _ = stdin.write_all(b"\n").await;
                }
                let out = spawned.wait_with_output().await.map_err(|e| {
                    EngineError::Transport(format!("failed to read local shell output: {e}"))
                })?;
                Ok(output_to_exec_result(out))
            }
            #[allow(unreachable_patterns)]
            _ => Err(EngineError::Transport(
                "POSIX script execution not supported on this transport".to_string(),
            )),
        }
    }

    pub fn browse_host_directory(
        &self,
        profile: &HostProfile,
        dir_path: Option<&str>,
    ) -> Result<HostDirectoryListing, EngineError> {
        if matches!(
            profile.transport,
            HostTransport::LocalUnixSocket { .. } | HostTransport::WindowsNamedPipe { .. }
        ) {
            return browse_local_directory(dir_path);
        }
        let timeout_secs = self.op_timeout_secs.max(10);
        if profile.is_remote_ssh() {
            let sftp_res = self.runtime.block_on(async {
                tokio::time::timeout(std::time::Duration::from_secs(timeout_secs), async {
                    let session = self.get_or_connect_ssh(profile).await?;
                    browse_sftp_directory(&session, dir_path).await
                })
                .await
                .map_err(|_| EngineError::Transport("Directory browse timed out".to_string()))?
            });
            match sftp_res {
                Ok(listing) => return Ok(listing),
                Err(err) if is_sftp_subsystem_unavailable(&err) => {
                    tracing::warn!(host = %profile.label, error = %err, "SFTP browse unavailable; falling back to sh -c");
                }
                Err(err) => return Err(err),
            }
        }
        let script = build_browse_dir_script(dir_path)?;
        let out = self.runtime.block_on(async {
            tokio::time::timeout(
                std::time::Duration::from_secs(timeout_secs),
                self.exec_posix_script_async(profile, &script),
            )
            .await
            .map_err(|_| EngineError::Transport("Directory browse timed out".to_string()))?
        })?;
        if out.exit_code != 0 && !out.stdout.contains("PWD\t") {
            let msg = if out.stdout.contains("ERR:") {
                out.stdout
            } else {
                format!("Failed to browse directory: {}", out.stderr.trim())
            };
            return parse_browse_dir_output(&msg);
        }
        parse_browse_dir_output(&out.stdout)
    }

    pub fn load_host_stack_workspace(
        &self,
        profile: &HostProfile,
        dir_path: &str,
    ) -> Result<HostStackWorkspace, EngineError> {
        if matches!(
            profile.transport,
            HostTransport::LocalUnixSocket { .. } | HostTransport::WindowsNamedPipe { .. }
        ) {
            return load_local_stack_workspace(dir_path);
        }
        let timeout_secs = self.op_timeout_secs.max(12);
        if profile.is_remote_ssh() {
            let sftp_res = self.runtime.block_on(async {
                tokio::time::timeout(std::time::Duration::from_secs(timeout_secs), async {
                    let session = self.get_or_connect_ssh(profile).await?;
                    load_sftp_stack_workspace(&session, dir_path).await
                })
                .await
                .map_err(|_| {
                    EngineError::Transport("Loading stack workspace timed out".to_string())
                })?
            });
            match sftp_res {
                Ok(ws) => return Ok(ws),
                Err(err) if is_sftp_subsystem_unavailable(&err) => {
                    tracing::warn!(host = %profile.label, error = %err, "SFTP workspace load unavailable; falling back to sh -c");
                }
                Err(err) => return Err(err),
            }
        }
        let script = build_load_workspace_script(dir_path)?;
        let out = self.runtime.block_on(async {
            tokio::time::timeout(
                std::time::Duration::from_secs(timeout_secs),
                self.exec_posix_script_async(profile, &script),
            )
            .await
            .map_err(|_| EngineError::Transport("Loading stack workspace timed out".to_string()))?
        })?;
        if out.exit_code != 0 && !out.stdout.contains("PWD\t") {
            let detail = out.stderr.trim();
            return Err(EngineError::Transport(if detail.is_empty() {
                format!("Cannot open stack folder '{dir_path}'")
            } else {
                format!("Cannot open stack folder '{dir_path}': {detail}")
            }));
        }
        parse_load_workspace_output(&out.stdout)
    }

    pub fn write_host_stack_file(
        &self,
        profile: &HostProfile,
        guard: WriteLockGuard,
        dir_path: &str,
        file_name: &str,
        content: &str,
    ) -> Result<(), EngineError> {
        if matches!(
            profile.transport,
            HostTransport::LocalUnixSocket { .. } | HostTransport::WindowsNamedPipe { .. }
        ) {
            return write_local_stack_file(guard, &profile.label, dir_path, file_name, content);
        }
        let timeout_secs = self.op_timeout_secs.max(10);
        if profile.is_remote_ssh() {
            guard
                .authorize(&profile.label, EngineOperation::SaveRemoteFile)
                .map_err(|_| EngineError::WriteLocked {
                    host_alias: profile.label.clone(),
                    operation: EngineOperation::SaveRemoteFile.label(),
                })?;
            let sftp_res = self.runtime.block_on(async {
                tokio::time::timeout(std::time::Duration::from_secs(timeout_secs), async {
                    let session = self.get_or_connect_ssh(profile).await?;
                    write_sftp_stack_file(&session, dir_path, file_name, content).await
                })
                .await
                .map_err(|_| EngineError::Transport("Saving stack file timed out".to_string()))?
            });
            match sftp_res {
                Ok(()) => return Ok(()),
                Err(err) if is_sftp_subsystem_unavailable(&err) => {
                    tracing::warn!(host = %profile.label, error = %err, "SFTP write unavailable; falling back to sh -c");
                }
                Err(err) => return Err(err),
            }
        }
        let script = build_write_file_script(guard, &profile.label, dir_path, file_name, content)?;
        let out = self.runtime.block_on(async {
            tokio::time::timeout(
                std::time::Duration::from_secs(timeout_secs),
                self.exec_posix_script_async(profile, &script),
            )
            .await
            .map_err(|_| EngineError::Transport("Saving stack file timed out".to_string()))?
        })?;
        if out.exit_code != 0 {
            return Err(EngineError::Transport(format!(
                "Failed saving '{file_name}': {}",
                out.stderr.trim()
            )));
        }
        Ok(())
    }

    pub fn create_host_stack_directory(
        &self,
        profile: &HostProfile,
        guard: WriteLockGuard,
        dir_path: &str,
        files: &[(String, String)],
    ) -> Result<HostStackWorkspace, EngineError> {
        if matches!(
            profile.transport,
            HostTransport::LocalUnixSocket { .. } | HostTransport::WindowsNamedPipe { .. }
        ) {
            return create_local_stack_directory(guard, &profile.label, dir_path, files);
        }
        let timeout_secs = self.op_timeout_secs.max(12);
        if profile.is_remote_ssh() {
            guard
                .authorize(&profile.label, EngineOperation::SaveRemoteFile)
                .map_err(|_| EngineError::WriteLocked {
                    host_alias: profile.label.clone(),
                    operation: EngineOperation::SaveRemoteFile.label(),
                })?;
            let sftp_res = self.runtime.block_on(async {
                tokio::time::timeout(std::time::Duration::from_secs(timeout_secs), async {
                    let session = self.get_or_connect_ssh(profile).await?;
                    create_sftp_stack_directory(&session, dir_path, files).await
                })
                .await
                .map_err(|_| {
                    EngineError::Transport("Creating stack folder timed out".to_string())
                })?
            });
            match sftp_res {
                Ok(ws) => return Ok(ws),
                Err(err) if is_sftp_subsystem_unavailable(&err) => {
                    tracing::warn!(host = %profile.label, error = %err, "SFTP create stack unavailable; falling back to sh -c");
                }
                Err(err) => return Err(err),
            }
        }
        let script = build_create_stack_script(guard, &profile.label, dir_path, files)?;
        let out = self.runtime.block_on(async {
            tokio::time::timeout(
                std::time::Duration::from_secs(timeout_secs),
                self.exec_posix_script_async(profile, &script),
            )
            .await
            .map_err(|_| EngineError::Transport("Creating stack folder timed out".to_string()))?
        })?;
        if out.exit_code != 0 {
            return Err(EngineError::Transport(format!(
                "Failed creating stack folder '{dir_path}': {}",
                out.stderr.trim()
            )));
        }
        self.load_host_stack_workspace(profile, dir_path)
    }

    pub fn mkdir_on_host(
        &self,
        profile: &HostProfile,
        guard: WriteLockGuard,
        parent_dir: &str,
        folder_name: &str,
    ) -> Result<String, EngineError> {
        guard
            .authorize(&profile.label, EngineOperation::SaveRemoteFile)
            .map_err(|_| EngineError::WriteLocked {
                host_alias: profile.label.clone(),
                operation: EngineOperation::SaveRemoteFile.label(),
            })?;
        let clean_folder = folder_name.trim();
        if clean_folder.is_empty()
            || clean_folder == "."
            || clean_folder == ".."
            || clean_folder.contains('/')
            || clean_folder.contains('\\')
            || clean_folder.chars().any(|c| c.is_control())
        {
            return Err(EngineError::InvalidInput(format!(
                "invalid folder name: {folder_name}"
            )));
        }
        if matches!(
            profile.transport,
            HostTransport::LocalUnixSocket { .. } | HostTransport::WindowsNamedPipe { .. }
        ) {
            let parent = expand_tilde_path(&validate_host_dir_path(parent_dir)?);
            let target = parent.join(clean_folder);
            std::fs::create_dir_all(&target).map_err(|e| {
                EngineError::Transport(format!("failed to create folder {}: {e}", target.display()))
            })?;
            return Ok(target.display().to_string());
        }
        let timeout_secs = self.op_timeout_secs.max(10);
        if profile.is_remote_ssh() {
            let sftp_res = self.runtime.block_on(async {
                tokio::time::timeout(std::time::Duration::from_secs(timeout_secs), async {
                    let session = self.get_or_connect_ssh(profile).await?;
                    mkdir_sftp(&session, parent_dir, clean_folder).await
                })
                .await
                .map_err(|_| EngineError::Transport("Creating directory timed out".to_string()))?
            });
            match sftp_res {
                Ok(created) => return Ok(created),
                Err(err) if is_sftp_subsystem_unavailable(&err) => {
                    tracing::warn!(host = %profile.label, error = %err, "SFTP mkdir unavailable; falling back to sh -c");
                }
                Err(err) => return Err(err),
            }
        }
        let full = posix_join(&validate_host_dir_path(parent_dir)?, clean_folder);
        let target_expr = if let Some(rest) = full.strip_prefix("~/") {
            format!("\"$HOME\"/{}", shell_escape(rest))
        } else {
            shell_escape(&full)
        };
        let script = format!("set -e\nmkdir -p -- {target_expr}\ncd -- {target_expr}\npwd\n");
        let out = self.runtime.block_on(async {
            tokio::time::timeout(
                std::time::Duration::from_secs(timeout_secs),
                self.exec_posix_script_async(profile, &script),
            )
            .await
            .map_err(|_| EngineError::Transport("Creating directory timed out".to_string()))?
        })?;
        if out.exit_code != 0 {
            return Err(EngineError::Transport(format!(
                "Failed creating directory: {}",
                out.stderr.trim()
            )));
        }
        Ok(out
            .stdout
            .lines()
            .next()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(&full)
            .to_string())
    }

    async fn probe_linux_host_metrics_async(
        &self,
        profile: &HostProfile,
        has_prior_cursor: bool,
    ) -> Option<LinuxHostMetricsSample> {
        let supports_posix_metrics = match &profile.transport {
            HostTransport::WslDistro { .. } | HostTransport::RemoteSsh { .. } => true,
            #[cfg(target_os = "linux")]
            HostTransport::LocalUnixSocket { .. } => true,
            _ => false,
        };
        if !supports_posix_metrics {
            return None;
        }
        let script = build_linux_host_metrics_script(!has_prior_cursor);
        let Ok(Ok(res)) = tokio::time::timeout(
            std::time::Duration::from_secs(2),
            self.exec_posix_script_async(profile, script),
        )
        .await
        else {
            return None;
        };
        if res.stdout.trim().is_empty() {
            return None;
        }
        Some(parse_linux_host_metrics_output(&res.stdout))
    }

    async fn probe_and_snapshot_async(
        &self,
        profile: &HostProfile,
        lock: Arc<RwLock<WriteLockMode>>,
    ) -> HostSnapshot {
        let mut effective_profile = profile.clone();
        let mut resolved_socket_path = None;
        if let HostTransport::WslDistro { distro_name, .. } = &profile.transport {
            let distro = distro_name.clone();
            let state = tokio::task::spawn_blocking(move || distro_state(&distro)).await;
            let state = match state {
                Ok(Ok(state)) => state,
                Ok(Err(err)) => {
                    let endpoint = endpoint_string(&profile.transport);
                    let diag = diagnose_error(
                        &profile.label,
                        &endpoint,
                        &format!("Failed to read WSL distro state: {err}"),
                        None,
                        None,
                    );
                    return blank_host_snapshot(
                        profile,
                        HostStatus::Error(diag.clone()),
                        Some(diag),
                    );
                }
                Err(err) => {
                    let endpoint = endpoint_string(&profile.transport);
                    let diag = diagnose_error(
                        &profile.label,
                        &endpoint,
                        &format!("WSL state lookup task failed: {err}"),
                        None,
                        None,
                    );
                    return blank_host_snapshot(
                        profile,
                        HostStatus::Error(diag.clone()),
                        Some(diag),
                    );
                }
            };
            match state {
                Some(WslState::Running) => {}
                Some(_) => {
                    if let Ok(mut cache) = self.resolved_wsl_sockets.lock() {
                        cache.remove(&profile.id);
                    }
                    self.cached_engines.lock().await.remove(&profile.id);
                    if let Ok(mut cursor) = self.metric_cursors.lock() {
                        cursor.remove(&profile.id);
                    }
                    // A stopped distro must stay stopped: never run a probe script
                    // inside it, because that would boot it again.
                    return blank_host_snapshot(profile, HostStatus::Stopped, None);
                }
                None => {
                    let endpoint = endpoint_string(&profile.transport);
                    let diag = diagnose_error(
                        &profile.label,
                        &endpoint,
                        &format!("WSL distro '{}' was not found", distro_name),
                        None,
                        None,
                    );
                    return blank_host_snapshot(
                        profile,
                        HostStatus::Error(diag.clone()),
                        Some(diag),
                    );
                }
            }
        }
        let has_cached_engine = self.cached_engines.lock().await.contains_key(&profile.id);
        let wsl_probe = if let HostTransport::WslDistro { distro_name, .. } = &profile.transport {
            let cached_sock = if has_cached_engine {
                self.resolved_wsl_sockets
                    .lock()
                    .ok()
                    .and_then(|c| c.get(&profile.id).cloned())
            } else {
                None
            };

            if let Some((sock_owned, detected_runtime)) = cached_sock {
                effective_profile.runtime = detected_runtime;
                effective_profile.transport = HostTransport::WslDistro {
                    distro_name: distro_name.clone(),
                    socket_path: sock_owned.clone(),
                };
                resolved_socket_path = Some(sock_owned);
                None
            } else {
                let distro_for_probe = distro_name.clone();
                let probe_res = tokio::task::spawn_blocking(move || {
                    probe_wsl_systemd_and_sockets(&distro_for_probe)
                })
                .await
                .map_err(|e| EngineError::Transport(format!("WSL probe task failed: {e}")))
                .and_then(|res| {
                    res.map_err(|e| EngineError::Transport(format!("WSL probe failed: {e}")))
                });

                match probe_res {
                    Ok(p) => {
                        if let Some((sock, detected_runtime)) = p.preferred_socket() {
                            let sock_owned = sock.to_string();
                            effective_profile.runtime = detected_runtime;
                            effective_profile.transport = HostTransport::WslDistro {
                                distro_name: distro_name.clone(),
                                socket_path: sock_owned.clone(),
                            };
                            resolved_socket_path = Some(sock_owned.clone());
                            if let Ok(mut cache) = self.resolved_wsl_sockets.lock() {
                                cache.insert(profile.id.clone(), (sock_owned, detected_runtime));
                            }
                            Some(p)
                        } else {
                            // Probe proved no accessible socket exists (or symlink permission denied).
                            // Do not attempt /var/run/docker.sock; surface SocketInactive / Diagnostic immediately.
                            if let Ok(mut cache) = self.resolved_wsl_sockets.lock() {
                                cache.remove(&profile.id);
                            }
                            self.cached_engines.lock().await.remove(&profile.id);
                            let endpoint = endpoint_string(&effective_profile.transport);
                            let raw_msg = if !p.systemd_enabled {
                                "WSL2 systemd boot is disabled in /etc/wsl.conf"
                            } else if p.podman_installed {
                                "No accessible container socket found; podman user socket is inactive"
                            } else {
                                "No accessible container socket found in WSL2 distro"
                            };
                            let diag = diagnose_error(
                                &effective_profile.label,
                                &endpoint,
                                raw_msg,
                                Some(&p),
                                None,
                            );
                            let status = if p.systemd_enabled {
                                HostStatus::SocketInactive
                            } else {
                                HostStatus::Error(diag.clone())
                            };
                            return HostSnapshot {
                                host_id: effective_profile.id.clone(),
                                status,
                                runtime: if p.podman_installed {
                                    RuntimeKind::PodmanRootless
                                } else {
                                    effective_profile.runtime
                                },
                                runtime_version: effective_profile.runtime_version.clone(),
                                containers: Vec::new(),
                                images: Vec::new(),
                                volumes: Vec::new(),
                                networks: Vec::new(),
                                pods: Vec::new(),
                                quadlets: Vec::new(),
                                linger_status: LingerStatus::Unknown,
                                telemetry: HostTelemetry::default(),
                                storage_breakdown: StorageBreakdown::default(),
                                top_processes: Vec::new(),
                                engine_events: Vec::new(),
                                diagnostic: Some(diag),
                                resolved_socket_path: None,
                            };
                        }
                    }
                    Err(err) => {
                        if let Ok(mut cache) = self.resolved_wsl_sockets.lock() {
                            cache.remove(&profile.id);
                        }
                        self.cached_engines.lock().await.remove(&profile.id);
                        let endpoint = endpoint_string(&effective_profile.transport);
                        let diag = diagnose_error(
                            &effective_profile.label,
                            &endpoint,
                            &err.to_string(),
                            None,
                            None,
                        );
                        return HostSnapshot {
                            host_id: effective_profile.id.clone(),
                            status: HostStatus::Error(diag.clone()),
                            runtime: effective_profile.runtime,
                            runtime_version: effective_profile.runtime_version.clone(),
                            containers: Vec::new(),
                            images: Vec::new(),
                            volumes: Vec::new(),
                            networks: Vec::new(),
                            pods: Vec::new(),
                            quadlets: Vec::new(),
                            linger_status: LingerStatus::Unknown,
                            telemetry: HostTelemetry::default(),
                            storage_breakdown: StorageBreakdown::default(),
                            top_processes: Vec::new(),
                            engine_events: Vec::new(),
                            diagnostic: Some(diag),
                            resolved_socket_path: None,
                        };
                    }
                }
            }
        } else {
            None
        };
        let endpoint = endpoint_string(&effective_profile.transport);
        let ssh_user = match &effective_profile.transport {
            HostTransport::RemoteSsh { user, .. } => Some(user.as_str()),
            _ => None,
        };

        let engine = match self.build_guarded_engine(&effective_profile, lock).await {
            Ok(engine) => engine,
            Err(err) => {
                tracing::warn!(
                    host = %effective_profile.label,
                    endpoint = %endpoint,
                    error = %err,
                    "host engine ping failed"
                );
                let diag = diagnose_error(
                    &effective_profile.label,
                    &endpoint,
                    &err.to_string(),
                    wsl_probe.as_ref(),
                    ssh_user,
                );
                return HostSnapshot {
                    host_id: effective_profile.id.clone(),
                    status: HostStatus::Error(diag.clone()),
                    runtime: effective_profile.runtime,
                    runtime_version: effective_profile.runtime_version.clone(),
                    containers: Vec::new(),
                    images: Vec::new(),
                    volumes: Vec::new(),
                    networks: Vec::new(),
                    pods: Vec::new(),
                    quadlets: Vec::new(),
                    linger_status: LingerStatus::Unknown,
                    telemetry: HostTelemetry::default(),
                    storage_breakdown: StorageBreakdown::default(),
                    top_processes: Vec::new(),
                    engine_events: Vec::new(),
                    diagnostic: Some(diag),
                    resolved_socket_path: resolved_socket_path.clone(),
                };
            }
        };

        let ping_result = match engine.ping().await {
            Ok(ping) => Ok(ping),
            Err(first_err)
                if matches!(effective_profile.transport, HostTransport::WslDistro { .. }) =>
            {
                tracing::warn!(
                    host = %effective_profile.label,
                    error = %first_err,
                    "initial WSL engine ping failed; retrying once after 500ms"
                );
                tokio::time::sleep(std::time::Duration::from_millis(500)).await;
                engine.ping().await
            }
            Err(err) => Err(err),
        };

        if resolved_socket_path.is_none()
            && matches!(effective_profile.transport, HostTransport::RemoteSsh { .. })
            && let Ok(cache) = self.resolved_ssh_sockets.lock()
            && let Some((sock, _)) = cache.get(&profile.id)
        {
            resolved_socket_path = Some(sock.clone());
        }

        match ping_result {
            Ok(ping) => {
                tracing::info!(
                    host = %effective_profile.label,
                    runtime = ?ping.runtime,
                    rtt_ms = ping.rtt_ms,
                    "host engine connected"
                );
                let has_prior_cursor = self
                    .metric_cursors
                    .lock()
                    .map(|g| g.contains_key(&effective_profile.id))
                    .unwrap_or(false);

                let is_podman = matches!(
                    ping.runtime,
                    RuntimeKind::PodmanRootful | RuntimeKind::PodmanRootless
                );
                let pods_fut = async {
                    if is_podman {
                        engine.list_pods().await.unwrap_or_default()
                    } else {
                        Vec::new()
                    }
                };
                let host_metrics_fut =
                    self.probe_linux_host_metrics_async(&effective_profile, has_prior_cursor);
                let info_fut = async {
                    tokio::time::timeout(std::time::Duration::from_secs(2), engine.engine_info())
                        .await
                        .ok()
                        .and_then(Result::ok)
                        .unwrap_or_default()
                };
                let df_fut = async {
                    tokio::time::timeout(std::time::Duration::from_secs(3), engine.disk_usage())
                        .await
                        .ok()
                        .and_then(Result::ok)
                        .unwrap_or_default()
                };
                let events_fut = async {
                    tokio::time::timeout(
                        std::time::Duration::from_secs(2),
                        engine.stream_events(Some(50)),
                    )
                    .await
                    .ok()
                    .and_then(Result::ok)
                    .unwrap_or_default()
                };

                let (
                    containers_res,
                    images_res,
                    volumes_res,
                    networks_res,
                    pods,
                    linux_metrics,
                    engine_host_info,
                    mut storage_breakdown,
                    engine_events,
                ) = tokio::join!(
                    engine.list_containers(true),
                    engine.list_images(),
                    engine.list_volumes(),
                    engine.list_networks(),
                    pods_fut,
                    host_metrics_fut,
                    info_fut,
                    df_fut,
                    events_fut,
                );

                let mut containers = containers_res.unwrap_or_default();
                let mut images = images_res.unwrap_or_default();
                recompute_image_in_use(&mut images, &containers);
                let volumes = volumes_res.unwrap_or_default();
                let networks = networks_res.unwrap_or_default();

                // Collect per-container stats via Podman's single bulk endpoint (<20ms) or concurrent Docker stats.
                let prev_cursor = self
                    .metric_cursors
                    .lock()
                    .ok()
                    .and_then(|g| g.get(&effective_profile.id).cloned());
                let mut next_container_cpu_ns: HashMap<String, (u64, u64)> = HashMap::new();
                let mut ctr_net_rx_sum = 0_u64;
                let mut ctr_net_tx_sum = 0_u64;

                let bulk_stats = tokio::time::timeout(
                    std::time::Duration::from_secs(2),
                    engine.bulk_container_stats(),
                )
                .await
                .ok()
                .and_then(Result::ok)
                .flatten();

                if let Some(raw_stats) = bulk_stats {
                    for stat in raw_stats {
                        ctr_net_rx_sum = ctr_net_rx_sum.saturating_add(stat.sample.net_rx_bytes);
                        ctr_net_tx_sum = ctr_net_tx_sum.saturating_add(stat.sample.net_tx_bytes);
                        if let (Some(c_ns), Some(s_ns)) = (stat.cpu_nano, stat.system_nano) {
                            next_container_cpu_ns
                                .insert(stat.sample.container_id.clone(), (c_ns, s_ns));
                        }
                        if let Some(ctr) = containers.iter_mut().find(|c| {
                            c.id.as_str() == stat.sample.container_id
                                || c.id.as_str().starts_with(&stat.sample.container_id)
                                || stat.sample.container_id.starts_with(c.id.as_str())
                        }) {
                            let computed_cpu = if let (Some(c_ns), Some(s_ns), Some(prev)) =
                                (stat.cpu_nano, stat.system_nano, prev_cursor.as_ref())
                                && let Some(&(prev_c, prev_s)) =
                                    prev.container_cpu_ns.get(&stat.sample.container_id)
                                && s_ns > prev_s
                                && c_ns >= prev_c
                            {
                                ((c_ns - prev_c) as f64 / (s_ns - prev_s) as f64) * 100.0
                            } else {
                                stat.sample.cpu_percent
                            };
                            ctr.cpu_percent = computed_cpu.max(0.0);
                            ctr.memory_bytes = stat.sample.memory_bytes;
                            ctr.net_rx_bytes = stat.sample.net_rx_bytes;
                            ctr.net_tx_bytes = stat.sample.net_tx_bytes;
                            ctr.pids = stat.sample.pids;
                        }
                    }
                } else {
                    let has_running = containers
                        .iter()
                        .any(|c| matches!(c.state, ContainerState::Running));
                    let cli_stats = if has_running && matches!(ping.runtime, RuntimeKind::Docker) {
                        self.probe_docker_cli_stats_async(&effective_profile).await
                    } else {
                        Vec::new()
                    };

                    if !cli_stats.is_empty() {
                        for stat in cli_stats {
                            ctr_net_rx_sum = ctr_net_rx_sum.saturating_add(stat.net_rx_bytes);
                            ctr_net_tx_sum = ctr_net_tx_sum.saturating_add(stat.net_tx_bytes);
                            if let Some(ctr) = containers.iter_mut().find(|c| {
                                c.id.as_str() == stat.container_id
                                    || c.id.as_str().starts_with(&stat.container_id)
                                    || stat.container_id.starts_with(c.id.as_str())
                            }) {
                                ctr.cpu_percent = stat.cpu_percent;
                                ctr.memory_bytes = stat.memory_bytes;
                                ctr.net_rx_bytes = stat.net_rx_bytes;
                                ctr.net_tx_bytes = stat.net_tx_bytes;
                                ctr.pids = stat.pids;
                            }
                        }
                    } else {
                        let running_ids: Vec<ContainerId> = containers
                            .iter()
                            .filter(|c| matches!(c.state, ContainerState::Running))
                            .take(64)
                            .map(|c| c.id.clone())
                            .collect();
                        let stat_futs = running_ids.iter().map(|cid| {
                            let eng = Arc::clone(&engine);
                            let cid = cid.clone();
                            async move {
                                tokio::time::timeout(
                                    std::time::Duration::from_secs(2),
                                    eng.container_stats(&cid),
                                )
                                .await
                                .ok()
                                .and_then(Result::ok)
                            }
                        });
                        for sample in join_all(stat_futs).await.into_iter().flatten() {
                            ctr_net_rx_sum = ctr_net_rx_sum.saturating_add(sample.net_rx_bytes);
                            ctr_net_tx_sum = ctr_net_tx_sum.saturating_add(sample.net_tx_bytes);
                            if let Some(ctr) = containers
                                .iter_mut()
                                .find(|c| c.id.as_str() == sample.container_id)
                            {
                                ctr.cpu_percent = sample.cpu_percent;
                                ctr.memory_bytes = sample.memory_bytes;
                                ctr.net_rx_bytes = sample.net_rx_bytes;
                                ctr.net_tx_bytes = sample.net_tx_bytes;
                                ctr.pids = sample.pids;
                            }
                        }
                    }
                }

                // Concurrent container `top` across up to 8 running non-infra workloads.
                let top_futs = containers
                    .iter()
                    .filter(|c| {
                        matches!(c.state, ContainerState::Running) && !c.name.ends_with("-infra")
                    })
                    .take(8)
                    .map(|c| {
                        let cid = c.id.clone();
                        let cname = c.name.clone();
                        let eng = Arc::clone(&engine);
                        async move {
                            tokio::time::timeout(
                                std::time::Duration::from_secs(2),
                                eng.container_top(&cid, &cname),
                            )
                            .await
                            .ok()
                            .and_then(Result::ok)
                            .unwrap_or_default()
                        }
                    });
                let top_processes: Vec<ProcessEntry> =
                    join_all(top_futs).await.into_iter().flatten().collect();

                if storage_breakdown.categories.is_empty()
                    && (!containers.is_empty() || !images.is_empty() || !volumes.is_empty())
                {
                    storage_breakdown = fallback_storage_breakdown(&containers, &images, &volumes);
                }

                let oci_storage_bytes: u64 = storage_breakdown
                    .categories
                    .iter()
                    .map(|c| c.size_bytes)
                    .sum();

                if let Some(lm) = linux_metrics
                    && lm.disk_total_bytes > 0
                {
                    storage_breakdown.host_total_bytes = lm.disk_total_bytes;
                    storage_breakdown.host_free_bytes = lm.disk_avail_bytes;
                }

                let now_inst = Instant::now();
                let curr_net_rx = linux_metrics
                    .filter(|lm| lm.net_rx_bytes > 0 || lm.net_tx_bytes > 0)
                    .map_or(ctr_net_rx_sum, |lm| lm.net_rx_bytes);
                let curr_net_tx = linux_metrics
                    .filter(|lm| lm.net_rx_bytes > 0 || lm.net_tx_bytes > 0)
                    .map_or(ctr_net_tx_sum, |lm| lm.net_tx_bytes);

                let (net_rx_rate, net_tx_rate) = if let Some(prev) = prev_cursor.as_ref() {
                    let elapsed = now_inst.duration_since(prev.sampled_at).as_secs_f64();
                    if elapsed >= 0.25 {
                        let rx = (curr_net_rx.saturating_sub(prev.net_rx_bytes) as f64 / elapsed)
                            .round() as u64;
                        let tx = (curr_net_tx.saturating_sub(prev.net_tx_bytes) as f64 / elapsed)
                            .round() as u64;
                        (rx, tx)
                    } else {
                        (0, 0)
                    }
                } else {
                    (0, 0)
                };

                let curr_cpu_ticks = linux_metrics.and_then(|lm| lm.cpu_2.or(lm.cpu_1));
                let host_cpu_percent = if let (Some(prev_ticks), Some(curr_ticks)) = (
                    prev_cursor.as_ref().and_then(|p| p.cpu_ticks),
                    curr_cpu_ticks,
                ) {
                    cpu_percent_from_ticks(prev_ticks, curr_ticks)
                } else if let Some(lm) = linux_metrics
                    && let (Some(t1), Some(t2)) = (lm.cpu_1, lm.cpu_2)
                {
                    cpu_percent_from_ticks(t1, t2)
                } else {
                    None
                };

                if let Ok(mut cursors) = self.metric_cursors.lock() {
                    cursors.insert(
                        effective_profile.id.clone(),
                        HostMetricCursor {
                            sampled_at: now_inst,
                            cpu_ticks: curr_cpu_ticks,
                            net_rx_bytes: curr_net_rx,
                            net_tx_bytes: curr_net_tx,
                            container_cpu_ns: next_container_cpu_ns,
                        },
                    );
                }

                let ctr_mem_sum: u64 = containers.iter().map(|c| c.memory_bytes).sum();
                let ctr_cpu_sum: f64 = containers.iter().map(|c| c.cpu_percent).sum();

                let mut telemetry = HostTelemetry::default();
                telemetry.cpu_percent =
                    host_cpu_percent.unwrap_or_else(|| ctr_cpu_sum.clamp(0.0, 100.0));
                if let Some(lm) = linux_metrics
                    && lm.mem_total_bytes > 0
                {
                    telemetry.memory_total_bytes = lm.mem_total_bytes;
                    telemetry.memory_used_bytes = lm.mem_used_bytes;
                } else {
                    telemetry.memory_total_bytes = engine_host_info.mem_total_bytes;
                    telemetry.memory_used_bytes = ctr_mem_sum;
                }
                telemetry.net_rx_bytes_per_sec = net_rx_rate;
                telemetry.net_tx_bytes_per_sec = net_tx_rate;
                if let Some(lm) = linux_metrics
                    && lm.disk_total_bytes > 0
                {
                    telemetry.storage_total_bytes = lm.disk_total_bytes;
                    telemetry.storage_used_bytes = lm.disk_used_bytes;
                } else {
                    telemetry.storage_total_bytes = storage_breakdown.host_total_bytes;
                    telemetry.storage_used_bytes = oci_storage_bytes;
                }

                HostSnapshot {
                    host_id: effective_profile.id.clone(),
                    status: HostStatus::Connected {
                        rtt_ms: Some(ping.rtt_ms),
                    },
                    runtime: ping.runtime,
                    runtime_version: ping.api_version,
                    containers,
                    images,
                    volumes,
                    networks,
                    pods,
                    quadlets: Vec::new(),
                    linger_status: LingerStatus::Unknown,
                    telemetry,
                    storage_breakdown,
                    top_processes,
                    engine_events,
                    diagnostic: None,
                    resolved_socket_path,
                }
            }
            Err(err) => {
                self.cached_engines.lock().await.remove(&profile.id);
                tracing::warn!(
                    host = %effective_profile.label,
                    endpoint = %endpoint,
                    error = %err,
                    "host engine ping failed"
                );
                let diag = diagnose_error(
                    &effective_profile.label,
                    &endpoint,
                    &err.to_string(),
                    wsl_probe.as_ref(),
                    ssh_user,
                );
                let status = if diag.code == "WSL_PODMAN_SOCKET_INACTIVE" {
                    HostStatus::SocketInactive
                } else {
                    HostStatus::Error(diag.clone())
                };
                HostSnapshot {
                    host_id: effective_profile.id.clone(),
                    status,
                    runtime: effective_profile.runtime,
                    runtime_version: effective_profile.runtime_version.clone(),
                    containers: Vec::new(),
                    images: Vec::new(),
                    volumes: Vec::new(),
                    networks: Vec::new(),
                    pods: Vec::new(),
                    quadlets: Vec::new(),
                    linger_status: LingerStatus::Unknown,
                    telemetry: HostTelemetry::default(),
                    storage_breakdown: StorageBreakdown::default(),
                    top_processes: Vec::new(),
                    engine_events: Vec::new(),
                    diagnostic: Some(diag),
                    resolved_socket_path,
                }
            }
        }
    }

    async fn build_guarded_engine(
        &self,
        profile: &HostProfile,
        lock: Arc<RwLock<WriteLockMode>>,
    ) -> Result<Arc<dyn EngineBackend>, EngineError> {
        {
            let guard = self.cached_engines.lock().await;
            if let Some(cached) = guard.get(&profile.id) {
                return Ok(Arc::clone(cached));
            }
        }

        let engine: Arc<dyn EngineBackend> = match &profile.transport {
            #[cfg(unix)]
            HostTransport::LocalUnixSocket { path } => {
                let connector = crate::transport::UnixSocketConnector::new(path);
                let http = HttpEngineClient::new(connector, profile.runtime);
                Arc::new(GuardedEngine::with_shared_lock(
                    http,
                    profile.label.clone(),
                    lock,
                ))
            }
            #[cfg(windows)]
            HostTransport::WindowsNamedPipe { pipe_name } => {
                let connector = crate::transport::NamedPipeConnector::new(pipe_name);
                let http = HttpEngineClient::new(connector, profile.runtime);
                Arc::new(GuardedEngine::with_shared_lock(
                    http,
                    profile.label.clone(),
                    lock,
                ))
            }
            HostTransport::WslDistro {
                distro_name,
                socket_path,
            } => {
                let (resolved_sock, resolved_runtime) = self
                    .resolved_wsl_sockets
                    .lock()
                    .ok()
                    .and_then(|c| c.get(&profile.id).cloned())
                    .unwrap_or_else(|| (socket_path.clone(), profile.runtime));
                let connector = WslRelayConnector::new(distro_name, &resolved_sock);
                let http = HttpEngineClient::new(connector, resolved_runtime);
                Arc::new(GuardedEngine::with_shared_lock(
                    http,
                    profile.label.clone(),
                    lock,
                ))
            }
            HostTransport::RemoteSsh {
                user, socket_path, ..
            } => {
                let session = self.get_or_connect_ssh(profile).await?;

                let (remote_sock, resolved_runtime) = if let Some(sock) = socket_path {
                    (sock.clone(), profile.runtime)
                } else if let Some(cached) = self
                    .resolved_ssh_sockets
                    .lock()
                    .ok()
                    .and_then(|m| m.get(&profile.id).cloned())
                {
                    cached
                } else {
                    match probe_remote_socket(&session).await {
                        RemoteSocketProbe::Accessible { path, runtime } => {
                            let val = (path, runtime);
                            if let Ok(mut cache) = self.resolved_ssh_sockets.lock() {
                                cache.insert(profile.id.clone(), val.clone());
                            }
                            val
                        }
                        RemoteSocketProbe::PermissionDenied { path, .. } => {
                            return Err(EngineError::Transport(format!(
                                "Permission denied accessing {path} on remote host (add user '{user}' to docker group: sudo usermod -aG docker {user})"
                            )));
                        }
                        RemoteSocketProbe::NotFound => {
                            ("/var/run/docker.sock".to_string(), profile.runtime)
                        }
                    }
                };
                tracing::info!(host = %profile.label, socket = %remote_sock, runtime = ?resolved_runtime, "using SSH engine socket");
                let prefer_podman = !matches!(resolved_runtime, RuntimeKind::Docker);
                let connector = SshSocketConnector::new(session, remote_sock, prefer_podman);
                let http = HttpEngineClient::new(connector, resolved_runtime);
                Arc::new(GuardedEngine::with_shared_lock(
                    http,
                    profile.label.clone(),
                    lock,
                ))
            }
            #[allow(unreachable_patterns)]
            other => {
                return Err(EngineError::Transport(format!(
                    "unsupported transport on current OS: {other:?}"
                )));
            }
        };

        let mut guard = self.cached_engines.lock().await;
        guard.insert(profile.id.clone(), Arc::clone(&engine));
        Ok(engine)
    }

    async fn probe_docker_cli_stats_async(&self, profile: &HostProfile) -> Vec<DockerCliStat> {
        let supports_posix = match &profile.transport {
            HostTransport::WslDistro { .. } | HostTransport::RemoteSsh { .. } => true,
            #[cfg(unix)]
            HostTransport::LocalUnixSocket { .. } => true,
            _ => false,
        };
        if !supports_posix {
            return Vec::new();
        }
        let script = r#"docker stats --no-stream --no-trunc --format "{{.ID}}\t{{.CPUPerc}}\t{{.MemUsage}}\t{{.NetIO}}\t{{.PIDs}}" 2>/dev/null"#;
        let Ok(Ok(res)) = tokio::time::timeout(
            std::time::Duration::from_secs(5),
            self.exec_posix_script_async(profile, script),
        )
        .await
        else {
            return Vec::new();
        };
        if res.exit_code != 0 && res.stdout.trim().is_empty() {
            return Vec::new();
        }
        parse_docker_stats_tsv(&res.stdout)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct DockerCliStat {
    pub container_id: String,
    pub cpu_percent: f64,
    pub memory_bytes: u64,
    pub net_rx_bytes: u64,
    pub net_tx_bytes: u64,
    pub pids: u64,
}

pub fn parse_docker_stats_tsv(output: &str) -> Vec<DockerCliStat> {
    output
        .lines()
        .filter_map(|line| {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                return None;
            }
            let mut parts = trimmed.split('\t');
            let id = parts.next()?.trim();
            if id.is_empty() {
                return None;
            }
            let cpu_raw = parts.next().unwrap_or("0%").trim();
            let mem_raw = parts.next().unwrap_or("0B / 0B").trim();
            let net_raw = parts.next().unwrap_or("0B / 0B").trim();
            let pids_raw = parts.next().unwrap_or("0").trim();

            let cpu_percent = cpu_raw
                .trim_end_matches('%')
                .trim()
                .parse::<f64>()
                .unwrap_or(0.0)
                .max(0.0);
            let mem_used_str = mem_raw.split('/').next().unwrap_or("0B").trim();
            let memory_bytes = parse_human_size_bytes(mem_used_str);
            let mut net_parts = net_raw.split('/');
            let net_rx_bytes = parse_human_size_bytes(net_parts.next().unwrap_or("0B").trim());
            let net_tx_bytes = parse_human_size_bytes(net_parts.next().unwrap_or("0B").trim());
            let pids = pids_raw.parse::<u64>().unwrap_or(0);

            Some(DockerCliStat {
                container_id: id.to_string(),
                cpu_percent,
                memory_bytes,
                net_rx_bytes,
                net_tx_bytes,
                pids,
            })
        })
        .collect()
}

pub fn parse_human_size_bytes(raw: &str) -> u64 {
    let clean = raw.trim();
    if clean.is_empty() || clean == "--" || clean == "-" {
        return 0;
    }
    let split_idx = clean
        .find(|c: char| !(c.is_ascii_digit() || c == '.'))
        .unwrap_or(clean.len());
    let num_part = clean[..split_idx].trim();
    let unit_part = clean[split_idx..].trim().to_ascii_lowercase();
    let Ok(val) = num_part.parse::<f64>() else {
        return 0;
    };
    if !val.is_finite() || val <= 0.0 {
        return 0;
    }
    let multiplier: f64 = match unit_part.as_str() {
        "" | "b" => 1.0,
        "kib" => 1024.0,
        "mib" => 1024.0 * 1024.0,
        "gib" => 1024.0 * 1024.0 * 1024.0,
        "tib" => 1024.0 * 1024.0 * 1024.0 * 1024.0,
        "kb" | "k" => 1000.0,
        "mb" | "m" => 1000.0 * 1000.0,
        "gb" | "g" => 1000.0 * 1000.0 * 1000.0,
        "tb" | "t" => 1000.0 * 1000.0 * 1000.0 * 1000.0,
        _ => 1.0,
    };
    (val * multiplier).round() as u64
}

const PODPANE_PWD_SENTINEL: &str = "__PODPANE_PWD__=";

pub fn build_container_exec_shell_cmd(
    runtime: RuntimeKind,
    container_id: &str,
    cwd: Option<&str>,
    command: &str,
) -> String {
    let bin = match runtime {
        RuntimeKind::Docker => "docker",
        RuntimeKind::PodmanRootful | RuntimeKind::PodmanRootless => "podman",
    };
    let inner = build_host_shell_cmd(cwd, command);
    format!(
        "{bin} exec {} sh -c {}",
        shell_escape(container_id),
        shell_escape(&inner)
    )
}

pub fn build_host_shell_cmd(cwd: Option<&str>, command: &str) -> String {
    let clean_cmd = command.trim();
    let prefix = match cwd.map(str::trim).filter(|s| !s.is_empty()) {
        Some(dir) if dir != "~" => format!("cd {} 2>/dev/null || true; ", shell_escape(dir)),
        _ => String::new(),
    };
    format!(
        "{prefix}{clean_cmd}; __ec=$?; printf '\\n{PODPANE_PWD_SENTINEL}%s\\n' \"$(pwd)\"; exit $__ec"
    )
}

fn extract_pwd_sentinel(stdout: &mut String) -> Option<String> {
    let mut found = None;
    let mut kept = Vec::new();
    for line in stdout.lines() {
        let clean = line.trim_end_matches('\r');
        if let Some(pwd) = clean.strip_prefix(PODPANE_PWD_SENTINEL) {
            let trimmed = pwd.trim();
            if !trimmed.is_empty() {
                found = Some(trimmed.to_string());
            }
        } else {
            kept.push(clean);
        }
    }
    *stdout = kept.join("\n");
    found
}

fn open_external_terminal_for_host(
    profile: &HostProfile,
    container_id: Option<&str>,
) -> Result<(), EngineError> {
    let rt_bin = match profile.runtime {
        RuntimeKind::Docker => "docker",
        RuntimeKind::PodmanRootful | RuntimeKind::PodmanRootless => "podman",
    };
    match &profile.transport {
        HostTransport::WslDistro { distro_name, .. } => {
            #[cfg(windows)]
            {
                let inner_args: Vec<String> = if let Some(cid) = container_id {
                    let shell_cmd = format!(
                        "{rt_bin} exec -it {} sh -c 'if command -v bash >/dev/null 2>&1; then exec bash; else exec sh; fi'",
                        shell_escape(cid)
                    );
                    vec![
                        "-d".to_string(),
                        distro_name.clone(),
                        "-e".to_string(),
                        "sh".to_string(),
                        "-c".to_string(),
                        shell_cmd,
                    ]
                } else {
                    vec!["-d".to_string(), distro_name.clone()]
                };
                if std::process::Command::new("wt.exe")
                    .arg("new-tab")
                    .arg("wsl.exe")
                    .args(&inner_args)
                    .spawn()
                    .is_ok()
                {
                    return Ok(());
                }
                std::process::Command::new("cmd.exe")
                    .args(["/C", "start", "wsl.exe"])
                    .args(&inner_args)
                    .spawn()
                    .map_err(|e| {
                        EngineError::Transport(format!("Failed to launch external terminal: {e}"))
                    })?;
                Ok(())
            }
            #[cfg(not(windows))]
            {
                let _ = (distro_name, container_id, rt_bin);
                Err(EngineError::Transport(
                    "WSL external terminal is only available on Windows".to_string(),
                ))
            }
        }
        HostTransport::RemoteSsh {
            hostname,
            port,
            user,
            identity_file,
            ..
        } => {
            let mut ssh_args = vec![
                "-t".to_string(),
                "-p".to_string(),
                port.to_string(),
                format!("{user}@{hostname}"),
            ];
            if let Some(id_path) = identity_file {
                let expanded = expand_tilde_path(&id_path.to_string_lossy());
                ssh_args.splice(
                    0..0,
                    ["-i".to_string(), expanded.to_string_lossy().into_owned()],
                );
            }
            if let Some(cid) = container_id {
                ssh_args.push(format!(
                    "{rt_bin} exec -it {} sh -c 'if command -v bash >/dev/null 2>&1; then exec bash; else exec sh; fi'",
                    shell_escape(cid)
                ));
            }
            #[cfg(windows)]
            {
                if std::process::Command::new("wt.exe")
                    .arg("new-tab")
                    .arg("ssh")
                    .args(&ssh_args)
                    .spawn()
                    .is_ok()
                {
                    return Ok(());
                }
                std::process::Command::new("cmd.exe")
                    .args(["/C", "start", "ssh"])
                    .args(&ssh_args)
                    .spawn()
                    .map_err(|e| {
                        EngineError::Transport(format!("Failed to launch SSH terminal: {e}"))
                    })?;
                Ok(())
            }
            #[cfg(target_os = "macos")]
            {
                let full_cmd = format!("ssh {}", ssh_args.join(" "));
                let apple = format!(
                    "tell application \"Terminal\" to do script \"{}\"",
                    full_cmd.replace('"', "\\\"")
                );
                std::process::Command::new("osascript")
                    .args(["-e", &apple])
                    .spawn()
                    .map_err(|e| {
                        EngineError::Transport(format!("Failed to launch Terminal.app: {e}"))
                    })?;
                Ok(())
            }
            #[cfg(all(unix, not(target_os = "macos")))]
            {
                for term in ["x-terminal-emulator", "gnome-terminal", "konsole", "xterm"] {
                    let ok = if term == "gnome-terminal" {
                        std::process::Command::new(term)
                            .arg("--")
                            .arg("ssh")
                            .args(&ssh_args)
                            .spawn()
                            .is_ok()
                    } else {
                        std::process::Command::new(term)
                            .arg("-e")
                            .arg("ssh")
                            .args(&ssh_args)
                            .spawn()
                            .is_ok()
                    };
                    if ok {
                        return Ok(());
                    }
                }
                Err(EngineError::Transport(format!(
                    "No desktop terminal found; run manually: ssh {}",
                    ssh_args.join(" ")
                )))
            }
        }
        #[allow(unreachable_patterns)]
        _ => Err(EngineError::Transport(
            "External terminal launch is available for WSL2 and SSH hosts; use inline commands for local sockets".to_string(),
        )),
    }
}

fn fallback_storage_breakdown(
    containers: &[ContainerSummary],
    images: &[ImageSummary],
    volumes: &[VolumeSummary],
) -> StorageBreakdown {
    let img_bytes: u64 = images.iter().map(|i| i.size_bytes).sum();
    let img_active = images.iter().filter(|i| i.in_use).count();
    let img_reclaim: u64 = images
        .iter()
        .filter(|i| i.dangling || !i.in_use)
        .map(|i| i.size_bytes)
        .sum();
    let vol_bytes: u64 = volumes.iter().filter_map(|v| v.size_bytes).sum();
    let vol_active = volumes.iter().filter(|v| !v.attached_to.is_empty()).count();
    let vol_reclaim: u64 = volumes
        .iter()
        .filter(|v| v.attached_to.is_empty())
        .filter_map(|v| v.size_bytes)
        .sum();
    let ctr_active = containers
        .iter()
        .filter(|c| matches!(c.state, ContainerState::Running))
        .count();

    let mut breakdown = StorageBreakdown::default();
    breakdown.categories = vec![
        DiskUsageCategory {
            label: "Images".to_string(),
            total_count: images.len(),
            active_count: img_active,
            size_bytes: img_bytes,
            reclaimable_bytes: img_reclaim,
        },
        DiskUsageCategory {
            label: "Containers".to_string(),
            total_count: containers.len(),
            active_count: ctr_active,
            size_bytes: 0,
            reclaimable_bytes: 0,
        },
        DiskUsageCategory {
            label: "Volumes".to_string(),
            total_count: volumes.len(),
            active_count: vol_active,
            size_bytes: vol_bytes,
            reclaimable_bytes: vol_reclaim,
        },
    ];
    breakdown
}

fn build_ssh_connect_config(
    alias: &str,
    hostname: &str,
    port: u16,
    user: &str,
    auth_method: SshAuthMethod,
    identity_file: Option<&Path>,
    proxy_jump: Option<&str>,
) -> SshConnectConfig {
    let mut cfg = SshConnectConfig::new(alias, hostname, user);
    cfg.port = port;
    cfg.auth_method = auth_method;
    cfg.identity_file = identity_file.map(Path::to_path_buf);
    if let Some(jump_host) = proxy_jump {
        cfg.proxy_jump = Some(SshJumpTarget {
            hostname: jump_host.to_string(),
            port: 22,
            user: user.to_string(),
            identity_file: cfg.identity_file.clone(),
        });
    }
    cfg
}

fn output_to_exec_result(out: std::process::Output) -> ExecResult {
    ExecResult {
        exit_code: i64::from(out.status.code().unwrap_or(-1)),
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
    }
}

fn blank_host_snapshot(
    profile: &HostProfile,
    status: HostStatus,
    diagnostic: Option<DiagnosticError>,
) -> HostSnapshot {
    HostSnapshot {
        host_id: profile.id.clone(),
        status,
        runtime: profile.runtime,
        runtime_version: profile.runtime_version.clone(),
        containers: Vec::new(),
        images: Vec::new(),
        volumes: Vec::new(),
        networks: Vec::new(),
        pods: Vec::new(),
        quadlets: Vec::new(),
        linger_status: LingerStatus::Unknown,
        telemetry: HostTelemetry::default(),
        storage_breakdown: StorageBreakdown::default(),
        top_processes: Vec::new(),
        engine_events: Vec::new(),
        diagnostic,
        resolved_socket_path: None,
    }
}

fn endpoint_string(transport: &HostTransport) -> String {
    match transport {
        HostTransport::LocalUnixSocket { path } => path.display().to_string(),
        HostTransport::WindowsNamedPipe { pipe_name } => pipe_name.clone(),
        HostTransport::WslDistro {
            distro_name,
            socket_path,
        } => format!("wsl://{distro_name}{socket_path}"),
        HostTransport::RemoteSsh {
            user,
            hostname,
            port,
            socket_path,
            ..
        } => {
            let sock = socket_path.as_deref().unwrap_or("/var/run/docker.sock");
            format!("ssh://{user}@{hostname}:{port}{sock}")
        }
    }
}

impl EngineManager {
    async fn get_or_connect_ssh(
        &self,
        profile: &HostProfile,
    ) -> Result<Arc<SshSession>, EngineError> {
        let HostTransport::RemoteSsh {
            alias,
            hostname,
            port,
            user,
            auth_method,
            identity_file,
            proxy_jump,
            ..
        } = &profile.transport
        else {
            return Err(EngineError::InvalidInput(
                "host does not use RemoteSsh transport".to_string(),
            ));
        };

        let existing = {
            let guard = self.ssh_sessions.lock().await;
            guard.get(&profile.id).cloned()
        };
        if let Some(s) = existing {
            if !s.is_closed().await {
                return Ok(s);
            }
            tracing::warn!(host = %profile.label, "cached SSH session closed; reconnecting");
            self.ssh_sessions.lock().await.remove(&profile.id);
        }

        let cfg = build_ssh_connect_config(
            alias,
            hostname,
            *port,
            user,
            *auth_method,
            identity_file.as_deref(),
            proxy_jump.as_deref(),
        );
        if *auth_method == SshAuthMethod::Password
            && !self.ssh_password_available(&profile.id, alias)
        {
            return Err(EngineError::AuthFailed(format!(
                "SSH password required for {}@{}:{}",
                user, hostname, port
            )));
        }
        let ephemeral = self
            .ephemeral_ssh_creds
            .lock()
            .ok()
            .and_then(|m| m.get(&profile.id).cloned());
        let creds = NativeKeyringStore::new();
        let policy = SshReconnectPolicy::default();
        let mut attempt = 0_u32;
        const MAX_SSH_CONNECT_ATTEMPTS: u32 = 3;
        let connected = loop {
            match SshSession::connect(cfg.clone(), Some(&creds), ephemeral.clone()).await {
                Ok(session) => break Arc::new(session),
                Err(err)
                    if attempt + 1 < MAX_SSH_CONNECT_ATTEMPTS
                        && matches!(err, EngineError::Ssh(_) | EngineError::Transport(_)) =>
                {
                    let delay = policy.backoff_for_attempt(attempt);
                    attempt += 1;
                    tracing::warn!(
                        host = %profile.label,
                        attempt,
                        delay_ms = delay.as_millis(),
                        error = %err,
                        "SSH connect failed; retrying with backoff"
                    );
                    tokio::time::sleep(delay).await;
                }
                Err(err) => return Err(err),
            }
        };
        let mut guard = self.ssh_sessions.lock().await;
        guard.insert(profile.id.clone(), Arc::clone(&connected));
        Ok(connected)
    }

    pub fn start_ssh_tunnel(
        &self,
        profile: &HostProfile,
        tunnel_id: &str,
        preferred_local_port: u16,
        remote_port: u16,
    ) -> Result<ActiveTunnelInfo, EngineError> {
        if !profile.is_remote_ssh() {
            return Err(EngineError::InvalidInput(
                "local SSH port forwarding is only available for Remote SSH hosts".to_string(),
            ));
        }
        let tunnel_id_owned = tunnel_id.to_string();
        self.runtime.block_on(async {
            let session = self.get_or_connect_ssh(profile).await?;
            let spec = PortForwardSpec {
                id: tunnel_id_owned.clone(),
                host_id: profile.id.clone(),
                local_port: preferred_local_port,
                remote_host: "127.0.0.1".to_string(),
                remote_port,
            };
            let local_port = self
                .tunnels
                .lock()
                .await
                .start_tunnel(spec, session)
                .await?;
            Ok(ActiveTunnelInfo {
                id: tunnel_id_owned,
                local_port,
                remote_port,
            })
        })
    }

    pub fn stop_ssh_tunnel(&self, tunnel_id: &str) -> bool {
        self.runtime
            .block_on(async { self.tunnels.lock().await.stop_tunnel_async(tunnel_id).await })
    }

    pub fn stop_all_ssh_tunnels(&self, host_id: &HostId) -> usize {
        self.runtime
            .block_on(async { self.tunnels.lock().await.stop_all_for_host(host_id) })
    }

    pub fn active_ssh_tunnels(&self, host_id: &HostId) -> Vec<ActiveTunnelInfo> {
        self.runtime.block_on(async {
            self.tunnels
                .lock()
                .await
                .active_for_host(host_id)
                .into_iter()
                .map(|s| ActiveTunnelInfo {
                    id: s.id,
                    local_port: s.local_port,
                    remote_port: s.remote_port,
                })
                .collect()
        })
    }
}

fn normalize_image_ref(raw: &str) -> &str {
    raw.strip_prefix("docker.io/library/")
        .or_else(|| raw.strip_prefix("docker.io/"))
        .unwrap_or(raw)
}

pub fn image_matches_container(img: &ImageSummary, container_image: &str) -> bool {
    let c_raw = container_image.trim();
    if c_raw.is_empty() {
        return false;
    }
    let id_hex = img.id.0.strip_prefix("sha256:").unwrap_or(&img.id.0);
    let c_hex = c_raw.strip_prefix("sha256:").unwrap_or(c_raw);
    if c_raw == img.id.0 || (!id_hex.is_empty() && (c_hex == id_hex || id_hex.starts_with(c_hex))) {
        return true;
    }
    if img.repository == "<none>" || img.repository.is_empty() {
        return false;
    }
    let full = format!("{}:{}", img.repository, img.tag);
    let norm_full = normalize_image_ref(&full);
    let norm_c = normalize_image_ref(c_raw);
    if c_raw == full || norm_c == norm_full {
        return true;
    }
    if img.tag == "latest" {
        let norm_repo = normalize_image_ref(&img.repository);
        return c_raw == img.repository || norm_c == norm_repo;
    }
    false
}

pub fn recompute_image_in_use(images: &mut [ImageSummary], containers: &[ContainerSummary]) {
    for img in images {
        if containers
            .iter()
            .any(|c| image_matches_container(img, &c.image))
        {
            img.in_use = true;
        }
    }
}

fn is_sftp_subsystem_unavailable(err: &EngineError) -> bool {
    let msg = err.to_string();
    msg.contains("sftp subsystem") || msg.contains("SFTP handshake failed")
}
