use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use podpane_platform::keyring::{CredentialStore, ssh_passphrase_account};
use podpane_platform::ssh::{SshAgentEndpoint, ssh_agent_endpoint};
use russh::ChannelMsg;
use russh::client::{self, Config, Handle, Handler};
use russh::keys::{HashAlg, PrivateKeyWithHashAlg, PublicKey, PublicKeyBase64, load_secret_key};
use tokio::sync::Mutex as AsyncMutex;
use zeroize::Zeroizing;

#[cfg(unix)]
use super::agent_unix as platform_agent;
#[cfg(windows)]
use super::agent_windows as platform_agent;
use super::known_hosts::{HostKeyStatus, default_known_hosts_path, verify_known_hosts_file};
use crate::client::ExecResult;
use crate::error::EngineError;
use crate::transport::AsyncEngineStream;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SshConnectConfig {
    pub alias: String,
    pub hostname: String,
    pub port: u16,
    pub user: String,
    pub identity_file: Option<PathBuf>,
    pub proxy_jump: Option<SshJumpTarget>,
    pub keepalive_secs: u64,
    pub connect_timeout_secs: u64,
    pub strict_host_key_checking: bool,
    pub known_hosts_path: Option<PathBuf>,
}

impl SshConnectConfig {
    pub fn new(
        alias: impl Into<String>,
        hostname: impl Into<String>,
        user: impl Into<String>,
    ) -> Self {
        Self {
            alias: alias.into(),
            hostname: hostname.into(),
            port: 22,
            user: user.into(),
            identity_file: None,
            proxy_jump: None,
            keepalive_secs: 15,
            connect_timeout_secs: 10,
            strict_host_key_checking: true,
            known_hosts_path: default_known_hosts_path(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SshJumpTarget {
    pub hostname: String,
    pub port: u16,
    pub user: String,
    pub identity_file: Option<PathBuf>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SshReconnectPolicy {
    pub initial_ms: u64,
    pub max_ms: u64,
    pub max_missed_keepalives: u8,
}

impl Default for SshReconnectPolicy {
    fn default() -> Self {
        Self {
            initial_ms: 1_000,
            max_ms: 15_000,
            max_missed_keepalives: 3,
        }
    }
}

impl SshReconnectPolicy {
    pub fn backoff_for_attempt(self, attempt: u32) -> Duration {
        let shift = attempt.min(6);
        let factor = 1_u64.checked_shl(shift).unwrap_or(u64::MAX);
        let ms = self.initial_ms.saturating_mul(factor).min(self.max_ms);
        Duration::from_millis(ms)
    }
}

struct PodpaneSshHandler {
    host: String,
    port: u16,
    strict_host_key_checking: bool,
    known_hosts_path: Option<PathBuf>,
    key_rejection: Arc<Mutex<Option<HostKeyStatus>>>,
}

impl Handler for PodpaneSshHandler {
    type Error = russh::Error;

    async fn check_server_key(
        &mut self,
        server_public_key: &PublicKey,
    ) -> Result<bool, Self::Error> {
        let alg = server_public_key.algorithm();
        let key_type = alg.as_str();
        let key_blob = server_public_key.public_key_base64();
        let status = match &self.known_hosts_path {
            Some(path) => verify_known_hosts_file(path, &self.host, self.port, key_type, &key_blob)
                .unwrap_or(HostKeyStatus::Unknown {
                    host: self.host.clone(),
                    port: self.port,
                    algorithm: key_type.to_string(),
                    fingerprint: "SHA256:unknown".to_string(),
                    key_blob_base64: key_blob.clone(),
                }),
            None => HostKeyStatus::Unknown {
                host: self.host.clone(),
                port: self.port,
                algorithm: key_type.to_string(),
                fingerprint: "SHA256:unknown".to_string(),
                key_blob_base64: key_blob,
            },
        };

        match &status {
            HostKeyStatus::Trusted => Ok(true),
            HostKeyStatus::Mismatch { .. } => {
                if let Ok(mut guard) = self.key_rejection.lock() {
                    *guard = Some(status);
                }
                Ok(false)
            }
            HostKeyStatus::Unknown { .. } => {
                if self.strict_host_key_checking {
                    if let Ok(mut guard) = self.key_rejection.lock() {
                        *guard = Some(status);
                    }
                    Ok(false)
                } else {
                    Ok(true)
                }
            }
        }
    }
}

pub struct SshSession {
    config: SshConnectConfig,
    handle: Arc<AsyncMutex<Handle<PodpaneSshHandler>>>,
    _bastion: Option<Box<SshSession>>,
    key_warnings: Vec<String>,
}

impl std::fmt::Debug for SshSession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SshSession")
            .field("alias", &self.config.alias)
            .field("hostname", &self.config.hostname)
            .field("port", &self.config.port)
            .field("user", &self.config.user)
            .finish_non_exhaustive()
    }
}

impl SshSession {
    pub async fn connect(
        config: SshConnectConfig,
        credentials: Option<&dyn CredentialStore>,
        password: Option<Zeroizing<String>>,
    ) -> Result<Self, EngineError> {
        let mut russh_cfg = Config {
            inactivity_timeout: Some(Duration::from_secs(config.connect_timeout_secs.max(5))),
            keepalive_interval: Some(Duration::from_secs(config.keepalive_secs.max(5))),
            keepalive_max: 3,
            preferred: russh::Preferred::DEFAULT,
            ..Default::default()
        };
        russh_cfg.nodelay = true;
        let russh_cfg = Arc::new(russh_cfg);

        let key_rejection = Arc::new(Mutex::new(None));
        let handler = PodpaneSshHandler {
            host: config.hostname.clone(),
            port: config.port,
            strict_host_key_checking: config.strict_host_key_checking,
            known_hosts_path: config.known_hosts_path.clone(),
            key_rejection: Arc::clone(&key_rejection),
        };

        let mut key_warnings = Vec::new();
        let (mut handle, bastion_session) = if let Some(jump) = &config.proxy_jump {
            let mut jump_cfg = SshConnectConfig::new(
                format!("{}-bastion", config.alias),
                jump.hostname.clone(),
                jump.user.clone(),
            );
            jump_cfg.port = jump.port;
            jump_cfg.identity_file = jump.identity_file.clone();
            jump_cfg.known_hosts_path = config.known_hosts_path.clone();
            jump_cfg.strict_host_key_checking = config.strict_host_key_checking;

            let bastion = Box::pin(Self::connect(jump_cfg, credentials, None)).await?;
            let stream = bastion
                .open_direct_tcpip(&config.hostname, config.port)
                .await?;
            let connect_res = tokio::time::timeout(
                Duration::from_secs(config.connect_timeout_secs),
                client::connect_stream(russh_cfg, stream, handler),
            )
            .await;
            let handle = Self::unwrap_connect_result(connect_res, &key_rejection)?;
            (handle, Some(Box::new(bastion)))
        } else {
            let addr = (config.hostname.as_str(), config.port);
            let connect_res = tokio::time::timeout(
                Duration::from_secs(config.connect_timeout_secs),
                client::connect(russh_cfg, addr, handler),
            )
            .await;
            let handle = Self::unwrap_connect_result(connect_res, &key_rejection)?;
            (handle, None)
        };

        Self::authenticate(
            &mut handle,
            &config,
            credentials,
            password,
            &mut key_warnings,
        )
        .await?;

        Ok(Self {
            config,
            handle: Arc::new(AsyncMutex::new(handle)),
            _bastion: bastion_session,
            key_warnings,
        })
    }

    fn unwrap_connect_result(
        connect_res: Result<
            Result<Handle<PodpaneSshHandler>, russh::Error>,
            tokio::time::error::Elapsed,
        >,
        key_rejection: &Arc<Mutex<Option<HostKeyStatus>>>,
    ) -> Result<Handle<PodpaneSshHandler>, EngineError> {
        match connect_res {
            Err(_) => Err(EngineError::Ssh("SSH handshake timed out".into())),
            Ok(Ok(handle)) => Ok(handle),
            Ok(Err(err)) => {
                if let Ok(mut guard) = key_rejection.lock()
                    && let Some(status) = guard.take()
                {
                    return Err(match status {
                        HostKeyStatus::Unknown {
                            host,
                            port,
                            algorithm,
                            fingerprint,
                            key_blob_base64,
                        } => EngineError::HostKeyUnknown {
                            host,
                            port,
                            algorithm,
                            fingerprint,
                            key_blob_base64,
                        },
                        HostKeyStatus::Mismatch {
                            host,
                            port,
                            expected_fingerprint,
                            actual_fingerprint,
                            line,
                        } => EngineError::HostKeyMismatch {
                            host,
                            port,
                            expected_fingerprint,
                            actual_fingerprint,
                            line,
                        },
                        HostKeyStatus::Trusted => EngineError::Ssh(err.to_string()),
                    });
                }
                Err(EngineError::Ssh(err.to_string()))
            }
        }
    }

    async fn authenticate(
        handle: &mut Handle<PodpaneSshHandler>,
        config: &SshConnectConfig,
        credentials: Option<&dyn CredentialStore>,
        password: Option<Zeroizing<String>>,
        key_warnings: &mut Vec<String>,
    ) -> Result<(), EngineError> {
        if Self::try_agent_auth(handle, &config.user).await? {
            return Ok(());
        }

        if let Some(id_path) = &config.identity_file {
            if let Some(warn) = platform_agent::check_key_permissions(id_path) {
                key_warnings.push(warn);
            }
            let passphrase = credentials.and_then(|store| {
                store
                    .get_secret(&ssh_passphrase_account(&format!(
                        "passphrase:{}",
                        id_path.display()
                    )))
                    .ok()
                    .flatten()
            });
            if Self::try_keyfile_auth(
                handle,
                &config.user,
                id_path,
                passphrase.as_deref().map(|z| z.as_str()),
            )
            .await?
            {
                return Ok(());
            }
        }

        let pw = password.or_else(|| {
            credentials.and_then(|store| {
                store
                    .get_secret(&ssh_passphrase_account(&config.alias))
                    .ok()
                    .flatten()
            })
        });
        if let Some(secret) = pw {
            let auth_res = handle
                .authenticate_password(&config.user, secret.as_str())
                .await
                .map_err(|e| EngineError::AuthFailed(e.to_string()))?;
            if auth_res.success() {
                return Ok(());
            }
        }

        Err(EngineError::AuthFailed(format!(
            "authentication rejected for {}@{}:{}",
            config.user, config.hostname, config.port
        )))
    }

    async fn try_agent_auth(
        handle: &mut Handle<PodpaneSshHandler>,
        user: &str,
    ) -> Result<bool, EngineError> {
        let Some(endpoint) = ssh_agent_endpoint() else {
            return Ok(false);
        };
        let best_rsa = handle
            .best_supported_rsa_hash()
            .await
            .ok()
            .flatten()
            .flatten();

        match endpoint {
            #[cfg(unix)]
            SshAgentEndpoint::UnixSocket(path) => {
                let Ok(mut agent) = platform_agent::connect_unix_agent(&path).await else {
                    return Ok(false);
                };
                let Ok(keys) = agent.request_identities().await else {
                    return Ok(false);
                };
                for pubkey in keys {
                    let alg = if pubkey.algorithm().is_rsa() {
                        best_rsa.or(Some(HashAlg::Sha512))
                    } else {
                        None
                    };
                    if let Ok(res) = handle
                        .authenticate_publickey_with(user, pubkey, alg, &mut agent)
                        .await
                        && res.success()
                    {
                        return Ok(true);
                    }
                }
            }
            #[cfg(windows)]
            SshAgentEndpoint::WindowsNamedPipe(pipe) => {
                let Ok(mut agent) = platform_agent::connect_windows_agent(&pipe).await else {
                    return Ok(false);
                };
                let Ok(keys) = agent.request_identities().await else {
                    return Ok(false);
                };
                for pubkey in keys {
                    let alg = if pubkey.algorithm().is_rsa() {
                        best_rsa.or(Some(HashAlg::Sha512))
                    } else {
                        None
                    };
                    if let Ok(res) = handle
                        .authenticate_publickey_with(user, pubkey, alg, &mut agent)
                        .await
                        && res.success()
                    {
                        return Ok(true);
                    }
                }
            }
            #[allow(unreachable_patterns)]
            _ => {}
        }

        Ok(false)
    }

    async fn try_keyfile_auth(
        handle: &mut Handle<PodpaneSshHandler>,
        user: &str,
        path: &std::path::Path,
        passphrase: Option<&str>,
    ) -> Result<bool, EngineError> {
        let key_pair = load_secret_key(path, passphrase).map_err(|e| {
            EngineError::AuthFailed(format!("failed to load {}: {e}", path.display()))
        })?;
        let best_rsa = handle
            .best_supported_rsa_hash()
            .await
            .ok()
            .flatten()
            .flatten();
        let hash_alg = if key_pair.algorithm().is_rsa() {
            best_rsa.or(Some(HashAlg::Sha512))
        } else {
            None
        };
        let res = handle
            .authenticate_publickey(
                user,
                PrivateKeyWithHashAlg::new(Arc::new(key_pair), hash_alg),
            )
            .await
            .map_err(|e| EngineError::AuthFailed(e.to_string()))?;
        Ok(res.success())
    }

    pub fn config(&self) -> &SshConnectConfig {
        &self.config
    }

    pub fn key_warnings(&self) -> &[String] {
        &self.key_warnings
    }

    pub fn endpoint_label(&self) -> String {
        format!(
            "{}@{}:{}",
            self.config.user, self.config.hostname, self.config.port
        )
    }

    pub async fn send_keepalive(&self) -> Result<(), EngineError> {
        let guard = self.handle.lock().await;
        guard
            .send_ping()
            .await
            .map_err(|e| EngineError::Ssh(format!("SSH keepalive failed: {e}")))
    }

    pub async fn open_streamlocal(
        &self,
        socket_path: &str,
    ) -> Result<Box<dyn AsyncEngineStream>, EngineError> {
        let guard = self.handle.lock().await;
        let channel = guard
            .channel_open_direct_streamlocal(socket_path)
            .await
            .map_err(|e| {
                EngineError::Transport(format!("SSH streamlocal '{socket_path}' failed: {e}"))
            })?;
        Ok(Box::new(channel.into_stream()))
    }

    pub async fn open_exec_stream(
        &self,
        command: &str,
    ) -> Result<Box<dyn AsyncEngineStream>, EngineError> {
        let guard = self.handle.lock().await;
        let channel = guard
            .channel_open_session()
            .await
            .map_err(|e| EngineError::Ssh(format!("failed to open SSH exec channel: {e}")))?;
        channel
            .exec(true, command)
            .await
            .map_err(|e| EngineError::Ssh(format!("SSH exec failed: {e}")))?;
        Ok(Box::new(channel.into_stream()))
    }

    pub async fn exec_command(&self, command: &str) -> Result<ExecResult, EngineError> {
        let guard = self.handle.lock().await;
        let mut channel = guard
            .channel_open_session()
            .await
            .map_err(|e| EngineError::Ssh(format!("failed to open SSH session channel: {e}")))?;
        channel
            .exec(true, command)
            .await
            .map_err(|e| EngineError::Ssh(format!("SSH exec failed: {e}")))?;

        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        let mut exit_code = 0_i64;

        while let Some(msg) = channel.wait().await {
            match msg {
                ChannelMsg::Data { data } => stdout.extend_from_slice(&data),
                ChannelMsg::ExtendedData { data, ext: 1 } => {
                    stderr.extend_from_slice(&data);
                }
                ChannelMsg::ExitStatus { exit_status } => {
                    exit_code = i64::from(exit_status);
                }
                ChannelMsg::Eof | ChannelMsg::Close => break,
                _ => {}
            }
        }

        Ok(ExecResult {
            exit_code,
            stdout: String::from_utf8_lossy(&stdout).into_owned(),
            stderr: String::from_utf8_lossy(&stderr).into_owned(),
        })
    }

    pub async fn open_direct_tcpip(
        &self,
        target_host: &str,
        target_port: u16,
    ) -> Result<russh::ChannelStream<client::Msg>, EngineError> {
        let guard = self.handle.lock().await;
        let channel = guard
            .channel_open_direct_tcpip(target_host, u32::from(target_port), "127.0.0.1", 0)
            .await
            .map_err(|e| {
                EngineError::Ssh(format!(
                    "SSH direct-tcpip to {target_host}:{target_port} failed: {e}"
                ))
            })?;
        Ok(channel.into_stream())
    }

    pub async fn open_sftp_channel(&self) -> Result<russh_sftp::client::SftpSession, EngineError> {
        let guard = self.handle.lock().await;
        let channel = guard
            .channel_open_session()
            .await
            .map_err(|e| EngineError::Ssh(format!("failed to open SFTP channel: {e}")))?;
        channel
            .request_subsystem(true, "sftp")
            .await
            .map_err(|e| EngineError::Ssh(format!("failed to start sftp subsystem: {e}")))?;
        russh_sftp::client::SftpSession::new(channel.into_stream())
            .await
            .map_err(|e| EngineError::Ssh(format!("SFTP handshake failed: {e}")))
    }
}
