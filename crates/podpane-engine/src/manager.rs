use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, RwLock};

use podpane_core::model::{
    ContainerId, ContainerSummary, DiagnosticError, HostId, HostProfile, HostStatus, HostTelemetry,
    HostTransport, RuntimeKind,
};
use podpane_core::safety::WriteLockMode;
use podpane_platform::keyring::{CredentialStore, NativeKeyringStore};
use podpane_platform::wsl::{probe_wsl_systemd_and_sockets, start_distro, stop_distro};
use tokio::runtime::{Builder, Runtime};

use crate::client::{ContainerEngine, GuardedEngine, LogOptions};
use crate::doctor::diagnose_error;
use crate::error::EngineError;
use crate::http_engine::HttpEngineClient;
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
    pub telemetry: HostTelemetry,
    pub diagnostic: Option<DiagnosticError>,
}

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
        self.runtime
            .block_on(async move { self.probe_and_snapshot_async(&profile, lock).await })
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
        self.runtime.block_on(async move {
            let engine = self.build_guarded_engine(&profile, lock).await?;
            match engine {
                AnyGuardedEngine::Local(e) => {
                    e.container_logs(
                        &container_id,
                        LogOptions {
                            tail,
                            timestamps: true,
                            follow: false,
                        },
                    )
                    .await
                }
                AnyGuardedEngine::Wsl(e) => {
                    e.container_logs(
                        &container_id,
                        LogOptions {
                            tail,
                            timestamps: true,
                            follow: false,
                        },
                    )
                    .await
                }
                AnyGuardedEngine::Ssh(e) => {
                    e.container_logs(
                        &container_id,
                        LogOptions {
                            tail,
                            timestamps: true,
                            follow: false,
                        },
                    )
                    .await
                }
            }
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
                    telemetry: HostTelemetry::default(),
                    diagnostic: Some(diag),
                };
            }
        };

        match engine.ping().await {
            Ok(ping) => {
                let containers = engine.list_containers(true).await.unwrap_or_default();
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
    ) -> Result<AnyGuardedEngine, EngineError> {
        match &profile.transport {
            #[cfg(unix)]
            HostTransport::LocalUnixSocket { path } => {
                let connector = crate::transport::UnixSocketConnector::new(path);
                let http = HttpEngineClient::new(connector, profile.runtime);
                Ok(AnyGuardedEngine::Local(GuardedEngine::with_shared_lock(
                    http,
                    profile.label.clone(),
                    lock,
                )))
            }
            #[cfg(windows)]
            HostTransport::WindowsNamedPipe { pipe_name } => {
                let connector = crate::transport::NamedPipeConnector::new(pipe_name);
                let http = HttpEngineClient::new(connector, profile.runtime);
                Ok(AnyGuardedEngine::Local(GuardedEngine::with_shared_lock(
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
                Ok(AnyGuardedEngine::Wsl(GuardedEngine::with_shared_lock(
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
                Ok(AnyGuardedEngine::Ssh(GuardedEngine::with_shared_lock(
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

enum AnyGuardedEngine {
    #[cfg(unix)]
    Local(GuardedEngine<HttpEngineClient<crate::transport::UnixSocketConnector>>),
    #[cfg(windows)]
    Local(GuardedEngine<HttpEngineClient<crate::transport::NamedPipeConnector>>),
    Wsl(GuardedEngine<HttpEngineClient<WslRelayConnector>>),
    Ssh(GuardedEngine<HttpEngineClient<SshSocketConnector>>),
}

impl AnyGuardedEngine {
    async fn ping(&self) -> Result<crate::client::PingInfo, EngineError> {
        match self {
            Self::Local(e) => e.ping().await,
            Self::Wsl(e) => e.ping().await,
            Self::Ssh(e) => e.ping().await,
        }
    }

    async fn list_containers(&self, all: bool) -> Result<Vec<ContainerSummary>, EngineError> {
        match self {
            Self::Local(e) => e.list_containers(all).await,
            Self::Wsl(e) => e.list_containers(all).await,
            Self::Ssh(e) => e.list_containers(all).await,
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
