use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use podpane_core::model::SshAuthMethod;
use podpane_platform::keyring::{CredentialStore, ssh_passphrase_account, ssh_password_account};
use podpane_platform::ssh::{
    SshAgentEndpoint, default_ssh_dir, expand_tilde_path, ssh_agent_endpoint,
};
use russh::ChannelMsg;
use russh::client::{self, Config, Handle, Handler, KeyboardInteractiveAuthResponse};
use russh::keys::{HashAlg, PrivateKeyWithHashAlg, PublicKey, PublicKeyBase64, load_secret_key};
use socket2::{SockRef, TcpKeepalive};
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

#[derive(Clone, Default)]
pub struct SshRuntimeCredentials {
    pub method: SshAuthMethod,
    pub passphrase: Option<Zeroizing<String>>,
    pub password: Option<Zeroizing<String>>,
}

impl std::fmt::Debug for SshRuntimeCredentials {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SshRuntimeCredentials")
            .field("method", &self.method)
            .field(
                "passphrase",
                &self.passphrase.as_ref().map(|_| "[REDACTED]"),
            )
            .field("password", &self.password.as_ref().map(|_| "[REDACTED]"))
            .finish()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SshConnectConfig {
    pub alias: String,
    pub hostname: String,
    pub port: u16,
    pub user: String,
    pub auth_method: SshAuthMethod,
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
            auth_method: SshAuthMethod::Auto,
            identity_file: None,
            proxy_jump: None,
            keepalive_secs: 15,
            connect_timeout_secs: 15,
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
    fn configure_tcp_keepalive(stream: &tokio::net::TcpStream) {
        // OxideTerm-aligned OS TCP keepalive so NAT gateways/firewalls observe periodic
        // liveness and dead connections fail promptly instead of waiting hours.
        let keepalive = TcpKeepalive::new().with_time(Duration::from_secs(30));
        #[cfg(any(
            target_os = "freebsd",
            target_os = "ios",
            target_os = "linux",
            target_os = "macos",
            target_os = "netbsd",
            target_os = "windows",
        ))]
        let keepalive = keepalive.with_interval(Duration::from_secs(10));
        let _ = SockRef::from(stream).set_tcp_keepalive(&keepalive);
    }

    pub async fn connect(
        config: SshConnectConfig,
        credentials: Option<&dyn CredentialStore>,
        runtime_creds: Option<SshRuntimeCredentials>,
    ) -> Result<Self, EngineError> {
        let mut russh_cfg = Config {
            inactivity_timeout: None,
            keepalive_interval: Some(Duration::from_secs(config.keepalive_secs.clamp(5, 30))),
            keepalive_max: 3,
            window_size: 32 * 1024 * 1024,
            maximum_packet_size: 256 * 1024,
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
        let timeout_secs = config.connect_timeout_secs.max(5);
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
                Duration::from_secs(timeout_secs),
                client::connect_stream(russh_cfg, stream, handler),
            )
            .await;
            let handle = Self::unwrap_connect_result(connect_res, &key_rejection)?;
            (handle, Some(Box::new(bastion)))
        } else {
            let addr = (config.hostname.as_str(), config.port);
            tracing::info!(host = %config.hostname, port = config.port, timeout_secs, "connecting SSH TCP socket");
            let tcp_stream = match tokio::time::timeout(
                Duration::from_secs(timeout_secs),
                tokio::net::TcpStream::connect(addr),
            )
            .await
            {
                Ok(Ok(stream)) => stream,
                Ok(Err(err)) => {
                    tracing::warn!(host = %config.hostname, port = config.port, error = %err, "SSH TCP connect failed");
                    return Err(EngineError::Ssh(format!(
                        "TCP connection to {}:{} failed: {err}",
                        config.hostname, config.port
                    )));
                }
                Err(_) => {
                    tracing::warn!(host = %config.hostname, port = config.port, timeout_secs, "SSH TCP connect timed out");
                    return Err(EngineError::Ssh(format!(
                        "TCP connection to {}:{} timed out after {timeout_secs}s (check IP/port, firewall, or LAN/VPN reachability)",
                        config.hostname, config.port
                    )));
                }
            };
            let _ = tcp_stream.set_nodelay(true);
            Self::configure_tcp_keepalive(&tcp_stream);
            tracing::info!(host = %config.hostname, port = config.port, "TCP connected; starting SSH handshake");

            let connect_res = tokio::time::timeout(
                Duration::from_secs(timeout_secs),
                client::connect_stream(russh_cfg, tcp_stream, handler),
            )
            .await;
            let handle = Self::unwrap_connect_result(connect_res, &key_rejection)?;
            (handle, None)
        };

        Self::authenticate(
            &mut handle,
            &config,
            credentials,
            runtime_creds,
            &mut key_warnings,
        )
        .await?;

        tracing::info!(user = %config.user, host = %config.hostname, port = config.port, "SSH session authenticated");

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
        runtime_creds: Option<SshRuntimeCredentials>,
        key_warnings: &mut Vec<String>,
    ) -> Result<(), EngineError> {
        let effective_method = runtime_creds
            .as_ref()
            .map(|c| c.method)
            .unwrap_or(config.auth_method);

        match effective_method {
            SshAuthMethod::Auto => {
                if Self::try_agent_auth(handle, &config.user).await? {
                    return Ok(());
                }

                let mut last_key_hint: Option<String> = None;
                let runtime_passphrase = runtime_creds
                    .as_ref()
                    .and_then(|c| c.passphrase.as_ref())
                    .filter(|s| !s.is_empty());

                if let Some(raw_id) = &config.identity_file {
                    let expanded = expand_tilde_path(&raw_id.to_string_lossy());
                    if !expanded.exists() {
                        last_key_hint = Some(format!(
                            "SSH private key file not found: {}",
                            expanded.display()
                        ));
                    } else {
                        if let Some(warn) = platform_agent::check_key_permissions(&expanded) {
                            key_warnings.push(warn);
                        }
                        let stored_pp =
                            resolve_key_passphrase(&expanded, runtime_passphrase, credentials);
                        match Self::try_keyfile_auth(
                            handle,
                            &config.user,
                            &expanded,
                            stored_pp.as_deref().map(|z| z.as_str()),
                        )
                        .await
                        {
                            Ok(true) => return Ok(()),
                            Ok(false) => {
                                last_key_hint = Some(format!(
                                    "SSH server rejected key {} for {}@{}:{}",
                                    expanded.display(),
                                    config.user,
                                    config.hostname,
                                    config.port
                                ));
                            }
                            Err(err) => {
                                last_key_hint = Some(err.to_string());
                            }
                        }
                    }
                } else {
                    for candidate in default_auto_key_candidates() {
                        if !candidate.exists() {
                            continue;
                        }
                        if let Some(warn) = platform_agent::check_key_permissions(&candidate) {
                            key_warnings.push(warn);
                        }
                        let stored_pp =
                            resolve_key_passphrase(&candidate, runtime_passphrase, credentials);
                        match Self::try_keyfile_auth(
                            handle,
                            &config.user,
                            &candidate,
                            stored_pp.as_deref().map(|z| z.as_str()),
                        )
                        .await
                        {
                            Ok(true) => return Ok(()),
                            Ok(false) => {
                                last_key_hint = Some(format!(
                                    "SSH server rejected default key {} for {}@{}:{}",
                                    candidate.display(),
                                    config.user,
                                    config.hostname,
                                    config.port
                                ));
                            }
                            Err(err) => {
                                last_key_hint = Some(err.to_string());
                            }
                        }
                    }
                }

                if let Some(secret) =
                    resolve_password(&config.alias, runtime_creds.as_ref(), credentials)
                {
                    if Self::try_password_or_kbd_interactive(handle, &config.user, secret.as_str())
                        .await?
                    {
                        return Ok(());
                    }
                    return Err(EngineError::AuthFailed(format!(
                        "SSH password rejected for {}@{}:{} (check password or verify PasswordAuthentication / PAM is enabled on the server)",
                        config.user, config.hostname, config.port
                    )));
                }

                if let Some(hint) = last_key_hint {
                    return Err(EngineError::AuthFailed(hint));
                }

                Err(EngineError::AuthFailed(format!(
                    "SSH authentication failed for {}@{}:{} (SSH Agent and default keys ~/.ssh/id_ed25519 / ~/.ssh/id_rsa did not succeed; try selecting SSH Key or Password)",
                    config.user, config.hostname, config.port
                )))
            }
            SshAuthMethod::KeyFile => {
                let raw_path = config.identity_file.as_ref().ok_or_else(|| {
                    EngineError::AuthFailed(
                        "SSH private key path is required for SSH Key authentication".to_string(),
                    )
                })?;
                let expanded = expand_tilde_path(&raw_path.to_string_lossy());
                if expanded.as_os_str().is_empty() {
                    return Err(EngineError::AuthFailed(
                        "SSH private key path is required for SSH Key authentication".to_string(),
                    ));
                }
                if !expanded.exists() {
                    return Err(EngineError::AuthFailed(format!(
                        "SSH private key file not found: {}",
                        expanded.display()
                    )));
                }
                if let Some(warn) = platform_agent::check_key_permissions(&expanded) {
                    key_warnings.push(warn);
                }
                let runtime_passphrase = runtime_creds
                    .as_ref()
                    .and_then(|c| c.passphrase.as_ref())
                    .filter(|s| !s.is_empty());
                let passphrase = resolve_key_passphrase(&expanded, runtime_passphrase, credentials);
                if Self::try_keyfile_auth(
                    handle,
                    &config.user,
                    &expanded,
                    passphrase.as_deref().map(|z| z.as_str()),
                )
                .await?
                {
                    return Ok(());
                }
                Err(EngineError::AuthFailed(format!(
                    "SSH server rejected key {} for {}@{}:{} (verify ~/.ssh/authorized_keys on the server)",
                    expanded.display(),
                    config.user,
                    config.hostname,
                    config.port
                )))
            }
            SshAuthMethod::Password => {
                let secret = resolve_password(&config.alias, runtime_creds.as_ref(), credentials)
                    .ok_or_else(|| {
                    EngineError::AuthFailed(
                        "SSH password is required for Password authentication".to_string(),
                    )
                })?;
                if Self::try_password_or_kbd_interactive(handle, &config.user, secret.as_str())
                    .await?
                {
                    return Ok(());
                }
                Err(EngineError::AuthFailed(format!(
                    "SSH password rejected for {}@{}:{} (check password or verify PasswordAuthentication / PAM is enabled on the server)",
                    config.user, config.hostname, config.port
                )))
            }
        }
    }

    async fn try_password_or_kbd_interactive(
        handle: &mut Handle<PodpaneSshHandler>,
        user: &str,
        password: &str,
    ) -> Result<bool, EngineError> {
        let pw_res = handle
            .authenticate_password(user, password)
            .await
            .map_err(|e| {
                EngineError::AuthFailed(format!("SSH password authentication failed: {e}"))
            })?;
        if pw_res.success() {
            return Ok(true);
        }

        let Ok(mut kbd_state) = handle
            .authenticate_keyboard_interactive_start(user, None)
            .await
        else {
            return Ok(false);
        };
        for _ in 0..4 {
            match kbd_state {
                KeyboardInteractiveAuthResponse::Success => return Ok(true),
                KeyboardInteractiveAuthResponse::Failure { .. } => return Ok(false),
                KeyboardInteractiveAuthResponse::InfoRequest { prompts, .. } => {
                    let responses = vec![password.to_string(); prompts.len()];
                    match handle
                        .authenticate_keyboard_interactive_respond(responses)
                        .await
                    {
                        Ok(next) => kbd_state = next,
                        Err(_) => return Ok(false),
                    }
                }
            }
        }
        Ok(false)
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
        path: &Path,
        passphrase: Option<&str>,
    ) -> Result<bool, EngineError> {
        let key_pair = load_secret_key(path, passphrase)
            .map_err(|e| classify_key_load_error(path, passphrase.is_some(), &e.to_string()))?;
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
            .map_err(|e| {
                EngineError::AuthFailed(format!(
                    "SSH key authentication failed for {}: {e}",
                    path.display()
                ))
            })?;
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

    pub async fn is_closed(&self) -> bool {
        self.handle.lock().await.is_closed()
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

    pub async fn open_session_channel(&self) -> Result<russh::Channel<client::Msg>, EngineError> {
        let guard = self.handle.lock().await;
        guard
            .channel_open_session()
            .await
            .map_err(|e| EngineError::Ssh(format!("failed to open SSH PTY session channel: {e}")))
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

pub fn default_auto_key_candidates() -> Vec<PathBuf> {
    let Some(ssh_dir) = default_ssh_dir() else {
        return Vec::new();
    };
    vec![ssh_dir.join("id_ed25519"), ssh_dir.join("id_rsa")]
}

fn resolve_key_passphrase(
    key_path: &Path,
    runtime_passphrase: Option<&Zeroizing<String>>,
    credentials: Option<&dyn CredentialStore>,
) -> Option<Zeroizing<String>> {
    if let Some(pp) = runtime_passphrase
        && !pp.is_empty()
    {
        return Some(pp.clone());
    }
    credentials.and_then(|store| {
        store
            .get_secret(&ssh_passphrase_account(&format!(
                "passphrase:{}",
                key_path.display()
            )))
            .ok()
            .flatten()
    })
}

fn resolve_password(
    alias: &str,
    runtime_creds: Option<&SshRuntimeCredentials>,
    credentials: Option<&dyn CredentialStore>,
) -> Option<Zeroizing<String>> {
    if let Some(pw) = runtime_creds
        .and_then(|c| c.password.as_ref())
        .filter(|s| !s.is_empty())
    {
        return Some(pw.clone());
    }
    credentials.and_then(|store| {
        store
            .get_secret(&ssh_password_account(alias))
            .ok()
            .flatten()
            .or_else(|| {
                store
                    .get_secret(&ssh_passphrase_account(alias))
                    .ok()
                    .flatten()
            })
    })
}

pub fn classify_key_load_error(path: &Path, has_passphrase: bool, raw_error: &str) -> EngineError {
    let lower = raw_error.to_ascii_lowercase();
    if lower.contains("not found") || lower.contains("no such file") || lower.contains("os error 2")
    {
        return EngineError::AuthFailed(format!(
            "SSH private key file not found: {}",
            path.display()
        ));
    }
    if lower.contains("decrypt")
        || lower.contains("passphrase")
        || lower.contains("encrypted")
        || lower.contains("cipher")
        || lower.contains("password")
        || lower.contains("keyisencrypted")
    {
        let detail = if has_passphrase {
            "incorrect passphrase for encrypted SSH private key"
        } else {
            "SSH private key is encrypted and requires a passphrase"
        };
        return EngineError::AuthFailed(format!("{detail}: {}", path.display()));
    }
    EngineError::AuthFailed(format!(
        "failed to load SSH private key {}: {raw_error}",
        path.display()
    ))
}
