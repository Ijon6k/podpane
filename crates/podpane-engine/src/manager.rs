use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, RwLock};

use podpane_core::model::{
    ContainerId, ContainerInspect, ContainerSummary, DiagnosticError, HostId, HostProfile,
    HostStatus, HostTelemetry, HostTransport, ImageId, ImageInspect, ImageLayer, ImageSummary,
    LingerStatus, NetworkId, NetworkSummary, PodId, PodSummary, QuadletUnit, RuntimeKind,
    VolumeSummary, WritableDiffEntry,
};
use podpane_core::safety::WriteLockMode;
use podpane_platform::keyring::{CredentialStore, NativeKeyringStore};
use podpane_platform::wsl::{probe_wsl_systemd_and_sockets, start_distro, stop_distro};
use tokio::runtime::{Builder, Runtime};

use crate::client::{ContainerEngine, CreateNetworkSpec, GuardedEngine, LogOptions};
use crate::doctor::diagnose_error;
use crate::error::EngineError;
use crate::http_engine::HttpEngineClient;
use crate::podman::{CreatePodSpec, PodAction, PodmanEngine};
use crate::pty::SessionMultiplexer;
use crate::ssh::known_hosts::{default_known_hosts_path, trust_and_save_host_key};
use crate::ssh::session::{SshConnectConfig, SshJumpTarget, SshSession};
use crate::ssh::tunnel::TunnelRegistry;
use crate::transport::{SshSocketConnector, WslRelayConnector};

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
    pub diagnostic: Option<DiagnosticError>,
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

#[derive(Debug)]
pub struct EngineManager {
    runtime: Runtime,
    locks: Mutex<HashMap<HostId, Arc<RwLock<WriteLockMode>>>>,
    ssh_sessions: tokio::sync::Mutex<HashMap<HostId, Arc<SshSession>>>,
    pub tunnels: Mutex<TunnelRegistry>,
    pub multiplexer: Mutex<SessionMultiplexer>,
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
            ssh_sessions: tokio::sync::Mutex::new(HashMap::new()),
            tunnels: Mutex::new(TunnelRegistry::new()),
            multiplexer: Mutex::new(SessionMultiplexer::default()),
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
        let timeout_secs = self.op_timeout_secs.max(3);
        self.runtime.block_on(async move {
            match tokio::time::timeout(
                std::time::Duration::from_secs(timeout_secs),
                self.probe_and_snapshot_async(&profile, lock),
            )
            .await
            {
                Ok(snapshot) => snapshot,
                Err(_) => {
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
                        diagnostic: Some(diag),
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
    ) -> Result<(), EngineError> {
        let id = id.clone();
        self.run_engine_op(profile, move |e| async move {
            e.remove_container(&id, force, false).await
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

    pub fn test_ssh_connection(&self, profile: &HostProfile) -> Result<u32, EngineError> {
        let lock = self.write_lock_for_host(profile);
        let profile = profile.clone();
        self.runtime.block_on(async move {
            let engine = self.build_guarded_engine(&profile, lock).await?;
            let ping = engine.ping().await?;
            Ok(ping.rtt_ms)
        })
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

    async fn probe_and_snapshot_async(
        &self,
        profile: &HostProfile,
        lock: Arc<RwLock<WriteLockMode>>,
    ) -> HostSnapshot {
        let endpoint = endpoint_string(&profile.transport);
        let wsl_probe = if let HostTransport::WslDistro { distro_name, .. } = &profile.transport {
            probe_wsl_systemd_and_sockets(distro_name).ok()
        } else {
            None
        };
        let ssh_user = match &profile.transport {
            HostTransport::RemoteSsh { user, .. } => Some(user.as_str()),
            _ => None,
        };

        let engine = match self.build_guarded_engine(profile, lock).await {
            Ok(engine) => engine,
            Err(err) => {
                let diag = diagnose_error(
                    &profile.label,
                    &endpoint,
                    &err.to_string(),
                    wsl_probe.as_ref(),
                    ssh_user,
                );
                return HostSnapshot {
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
                    diagnostic: Some(diag),
                };
            }
        };

        match engine.ping().await {
            Ok(ping) => {
                let containers = engine.list_containers(true).await.unwrap_or_default();
                let images = engine.list_images().await.unwrap_or_default();
                let volumes = engine.list_volumes().await.unwrap_or_default();
                let networks = engine.list_networks().await.unwrap_or_default();
                let pods = if matches!(
                    ping.runtime,
                    RuntimeKind::PodmanRootful | RuntimeKind::PodmanRootless
                ) {
                    engine.list_pods().await.unwrap_or_default()
                } else {
                    Vec::new()
                };
                let mut telemetry = HostTelemetry::default();
                telemetry.cpu_percent = containers.iter().map(|c| c.cpu_percent).sum();
                telemetry.memory_used_bytes = containers.iter().map(|c| c.memory_bytes).sum();

                HostSnapshot {
                    host_id: profile.id.clone(),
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
                    diagnostic: None,
                }
            }
            Err(err) => {
                let diag = diagnose_error(
                    &profile.label,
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
                    diagnostic: Some(diag),
                }
            }
        }
    }

    async fn build_guarded_engine(
        &self,
        profile: &HostProfile,
        lock: Arc<RwLock<WriteLockMode>>,
    ) -> Result<Arc<dyn EngineBackend>, EngineError> {
        match &profile.transport {
            #[cfg(unix)]
            HostTransport::LocalUnixSocket { path } => {
                let connector = crate::transport::UnixSocketConnector::new(path);
                let http = HttpEngineClient::new(connector, profile.runtime);
                Ok(Arc::new(GuardedEngine::with_shared_lock(
                    http,
                    profile.label.clone(),
                    lock,
                )))
            }
            #[cfg(windows)]
            HostTransport::WindowsNamedPipe { pipe_name } => {
                let connector = crate::transport::NamedPipeConnector::new(pipe_name);
                let http = HttpEngineClient::new(connector, profile.runtime);
                Ok(Arc::new(GuardedEngine::with_shared_lock(
                    http,
                    profile.label.clone(),
                    lock,
                )))
            }
            HostTransport::WslDistro {
                distro_name,
                socket_path,
            } => {
                let connector = WslRelayConnector::new(distro_name, socket_path);
                let http = HttpEngineClient::new(connector, profile.runtime);
                Ok(Arc::new(GuardedEngine::with_shared_lock(
                    http,
                    profile.label.clone(),
                    lock,
                )))
            }
            HostTransport::RemoteSsh {
                alias,
                hostname,
                port,
                user,
                identity_file,
                proxy_jump,
                socket_path,
            } => {
                let existing = {
                    let guard = self.ssh_sessions.lock().await;
                    guard.get(&profile.id).cloned()
                };
                let session = if let Some(s) = existing {
                    s
                } else {
                    let mut cfg = SshConnectConfig::new(alias, hostname, user);
                    cfg.port = *port;
                    cfg.identity_file = identity_file.clone();
                    if let Some(jump_host) = proxy_jump {
                        cfg.proxy_jump = Some(SshJumpTarget {
                            hostname: jump_host.clone(),
                            port: 22,
                            user: user.clone(),
                            identity_file: identity_file.clone(),
                        });
                    }
                    let creds = NativeKeyringStore::new();
                    let cred_ref: Option<&dyn CredentialStore> = Some(&creds);
                    let connected = Arc::new(SshSession::connect(cfg, cred_ref, None).await?);
                    let mut guard = self.ssh_sessions.lock().await;
                    guard.insert(profile.id.clone(), Arc::clone(&connected));
                    connected
                };

                let remote_sock = socket_path
                    .clone()
                    .unwrap_or_else(|| "/var/run/docker.sock".to_string());
                let prefer_podman = !matches!(profile.runtime, RuntimeKind::Docker);
                let connector = SshSocketConnector::new(session, remote_sock, prefer_podman);
                let http = HttpEngineClient::new(connector, profile.runtime);
                Ok(Arc::new(GuardedEngine::with_shared_lock(
                    http,
                    profile.label.clone(),
                    lock,
                )))
            }
            #[allow(unreachable_patterns)]
            other => Err(EngineError::Transport(format!(
                "unsupported transport on current OS: {other:?}"
            ))),
        }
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
