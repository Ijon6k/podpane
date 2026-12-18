use std::fs::{self, File};
use std::io::Write;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::error::CoreError;
use crate::model::HostId;
use crate::theme::PodpaneTheme;

pub const CURRENT_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SafetySettings {
    pub remote_safe_mode_default: bool,
    pub lock_on_host_switch: bool,
    pub ssh_multiplexing: bool,
    pub auto_import_ssh_config: bool,
    pub strict_host_key_checking: bool,
    pub ssh_keepalive_secs: u64,
    pub ssh_connect_timeout_secs: u64,
}

impl Default for SafetySettings {
    fn default() -> Self {
        Self {
            remote_safe_mode_default: true,
            lock_on_host_switch: true,
            ssh_multiplexing: true,
            auto_import_ssh_config: true,
            strict_host_key_checking: true,
            ssh_keepalive_secs: 15,
            ssh_connect_timeout_secs: 10,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RegistryConfig {
    pub id: String,
    pub host: String,
    pub username: String,
    pub label: String,
}

impl Default for RegistryConfig {
    fn default() -> Self {
        Self {
            id: "docker.io".to_string(),
            host: "docker.io".to_string(),
            username: String::new(),
            label: "Docker Hub".to_string(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct EngineDiscoverySettings {
    pub discover_local_socket: bool,
    pub discover_wsl: bool,
    pub discover_macos_vms: bool,
    pub custom_socket_paths: Vec<String>,
    pub registries: Vec<RegistryConfig>,
}

impl Default for EngineDiscoverySettings {
    fn default() -> Self {
        Self {
            discover_local_socket: true,
            discover_wsl: true,
            discover_macos_vms: true,
            custom_socket_paths: Vec::new(),
            registries: vec![
                RegistryConfig {
                    id: "docker.io".to_string(),
                    host: "docker.io".to_string(),
                    username: String::new(),
                    label: "Docker Hub".to_string(),
                },
                RegistryConfig {
                    id: "ghcr.io".to_string(),
                    host: "ghcr.io".to_string(),
                    username: String::new(),
                    label: "GitHub Container Registry".to_string(),
                },
            ],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TerminalSettings {
    pub shell_fallback_chain: Vec<String>,
    pub scrollback_lines: usize,
    pub font_size_px: u16,
    pub show_log_timestamps: bool,
    pub soft_wrap_logs: bool,
}

impl Default for TerminalSettings {
    fn default() -> Self {
        Self {
            shell_fallback_chain: vec![
                "/bin/bash".to_string(),
                "/bin/sh".to_string(),
                "/bin/ash".to_string(),
            ],
            scrollback_lines: 5000,
            font_size_px: 12,
            show_log_timestamps: true,
            soft_wrap_logs: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SystemSettings {
    pub telemetry_interval_secs: u64,
    pub pause_when_unfocused: bool,
    pub log_retention_days: u32,
    pub reduced_motion: bool,
}

impl Default for SystemSettings {
    fn default() -> Self {
        Self {
            telemetry_interval_secs: 2,
            pause_when_unfocused: true,
            log_retention_days: 14,
            reduced_motion: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ReleaseChannel {
    #[default]
    Stable,
    Beta,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct UpdateSettings {
    pub channel: ReleaseChannel,
    pub auto_check_updates: bool,
    pub last_checked_label: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecentStackEntry {
    pub host_id: HostId,
    pub name: String,
    pub directory: String,
    #[serde(default)]
    pub is_git: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub schema_version: u32,
    pub theme: PodpaneTheme,
    pub safety: SafetySettings,
    pub engines: EngineDiscoverySettings,
    pub terminal: TerminalSettings,
    pub system: SystemSettings,
    pub updates: UpdateSettings,
    pub saved_hosts: Vec<crate::model::HostProfile>,
    pub recent_stacks: Vec<RecentStackEntry>,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            schema_version: CURRENT_SCHEMA_VERSION,
            theme: PodpaneTheme::dark_obsidian(),
            safety: SafetySettings::default(),
            engines: EngineDiscoverySettings::default(),
            terminal: TerminalSettings::default(),
            system: SystemSettings::default(),
            updates: UpdateSettings::default(),
            saved_hosts: Vec::new(),
            recent_stacks: Vec::new(),
        }
    }
}

impl AppSettings {
    pub fn validate_and_clamp(&mut self) -> Result<(), CoreError> {
        self.theme.validate()?;
        self.safety.ssh_keepalive_secs = self.safety.ssh_keepalive_secs.clamp(5, 300);
        self.safety.ssh_connect_timeout_secs = self.safety.ssh_connect_timeout_secs.clamp(3, 120);
        self.terminal.scrollback_lines = self.terminal.scrollback_lines.clamp(500, 50_000);
        self.terminal.font_size_px = self.terminal.font_size_px.clamp(10, 18);
        if self.terminal.shell_fallback_chain.is_empty() {
            self.terminal.shell_fallback_chain = vec!["/bin/sh".to_string()];
        }
        self.system.telemetry_interval_secs = self.system.telemetry_interval_secs.clamp(1, 60);
        self.system.log_retention_days = self.system.log_retention_days.clamp(1, 90);
        Ok(())
    }

    pub fn from_json_str(raw: &str) -> Result<Self, CoreError> {
        let mut parsed: Self =
            serde_json::from_str(raw).map_err(|err| CoreError::InvalidConfig(err.to_string()))?;
        parsed.validate_and_clamp()?;
        Ok(parsed)
    }

    pub fn to_pretty_json(&self) -> Result<String, CoreError> {
        self.theme.validate()?;
        serde_json::to_string_pretty(self).map_err(|err| CoreError::InvalidConfig(err.to_string()))
    }
}

pub fn save_settings_atomic(path: &Path, settings: &AppSettings) -> Result<(), CoreError> {
    let mut validated = settings.clone();
    validated.validate_and_clamp()?;
    let json = validated.to_pretty_json()?;

    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|err| {
            CoreError::InvalidConfig(format!("failed to create settings dir: {err}"))
        })?;
    }

    let tmp_path = path.with_extension("json.tmp");
    {
        let mut file = File::create(&tmp_path).map_err(|err| {
            CoreError::InvalidConfig(format!("failed to create temp settings file: {err}"))
        })?;
        file.write_all(json.as_bytes()).map_err(|err| {
            CoreError::InvalidConfig(format!("failed to write temp settings file: {err}"))
        })?;
        file.sync_all().map_err(|err| {
            CoreError::InvalidConfig(format!("failed to flush temp settings file: {err}"))
        })?;
    }

    fs::rename(&tmp_path, path).map_err(|err| {
        let _ = fs::remove_file(&tmp_path);
        CoreError::InvalidConfig(format!("failed to atomically replace settings file: {err}"))
    })?;

    Ok(())
}

pub fn load_settings_or_default(path: &Path) -> AppSettings {
    let Ok(raw) = fs::read_to_string(path) else {
        return AppSettings::default();
    };
    AppSettings::from_json_str(&raw).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atomic_save_load_round_trip_and_secret_exclusion() {
        let dir =
            std::env::temp_dir().join(format!("podpane-settings-test-{}", std::process::id()));
        let path = dir.join("settings.json");

        let mut settings = AppSettings {
            theme: PodpaneTheme::clean_light(),
            ..Default::default()
        };
        settings.safety.ssh_keepalive_secs = 25;
        settings.updates.auto_check_updates = false;
        settings.engines.registries.push(RegistryConfig {
            id: "quay.io".to_string(),
            host: "quay.io".to_string(),
            username: "deploy-bot".to_string(),
            label: "Quay".to_string(),
        });

        save_settings_atomic(&path, &settings).expect("atomic save should succeed");
        assert!(!path.with_extension("json.tmp").exists());

        let raw = fs::read_to_string(&path).expect("settings file should be readable");
        assert!(!raw.contains("password"));
        assert!(!raw.contains("token"));

        let loaded = load_settings_or_default(&path);
        assert_eq!(loaded, settings);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn saved_ssh_hosts_persist_without_secrets() {
        let dir = std::env::temp_dir().join(format!("podpane-hosts-test-{}", std::process::id()));
        let path = dir.join("settings.json");

        let mut settings = AppSettings::default();
        settings.saved_hosts.push(crate::model::HostProfile::new(
            crate::model::HostId::new("ssh-home"),
            "homeserver",
            crate::model::RuntimeKind::Docker,
            crate::model::HostTransport::RemoteSsh {
                alias: "homeserver".to_string(),
                hostname: "192.168.1.44".to_string(),
                port: 22,
                user: "pixy".to_string(),
                auth_method: crate::model::SshAuthMethod::Password,
                identity_file: None,
                proxy_jump: None,
                socket_path: None,
            },
        ));

        save_settings_atomic(&path, &settings).expect("save with saved_hosts should succeed");
        let raw = fs::read_to_string(&path).expect("settings file should be readable");
        assert!(!raw.contains("123456"));
        assert!(raw.contains("homeserver"));

        let loaded = load_settings_or_default(&path);
        assert_eq!(loaded.saved_hosts.len(), 1);
        assert_eq!(loaded.saved_hosts[0].label, "homeserver");

        let _ = fs::remove_dir_all(&dir);
    }
}
