pub mod parser;

#[cfg(not(target_os = "windows"))]
mod stub;
#[cfg(target_os = "windows")]
mod windows;

use crate::error::PlatformError;

pub use parser::{WslDistroInfo, WslState, parse_wsl_conf_systemd, parse_wsl_list_verbose};

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct WslProbeResult {
    pub distro: String,
    pub systemd_enabled: bool,
    pub docker_socket_ready: bool,
    pub podman_socket_path: Option<String>,
}

impl WslProbeResult {
    pub fn new(
        distro: impl Into<String>,
        systemd_enabled: bool,
        docker_socket_ready: bool,
        podman_socket_path: Option<String>,
    ) -> Self {
        Self {
            distro: distro.into(),
            systemd_enabled,
            docker_socket_ready,
            podman_socket_path,
        }
    }
}

pub fn list_distros() -> Result<Vec<WslDistroInfo>, PlatformError> {
    #[cfg(target_os = "windows")]
    {
        windows::list_distros()
    }
    #[cfg(not(target_os = "windows"))]
    {
        stub::list_distros()
    }
}

pub fn start_distro(distro: &str) -> Result<(), PlatformError> {
    #[cfg(target_os = "windows")]
    {
        windows::start_distro(distro)
    }
    #[cfg(not(target_os = "windows"))]
    {
        stub::start_distro(distro)
    }
}

pub fn stop_distro(distro: &str) -> Result<(), PlatformError> {
    #[cfg(target_os = "windows")]
    {
        windows::stop_distro(distro)
    }
    #[cfg(not(target_os = "windows"))]
    {
        stub::stop_distro(distro)
    }
}

pub fn read_wsl_ssh_config(distro: &str) -> Result<Option<String>, PlatformError> {
    #[cfg(target_os = "windows")]
    {
        windows::read_wsl_ssh_config(distro)
    }
    #[cfg(not(target_os = "windows"))]
    {
        stub::read_wsl_ssh_config(distro)
    }
}

pub fn probe_wsl_systemd_and_sockets(distro: &str) -> Result<WslProbeResult, PlatformError> {
    #[cfg(target_os = "windows")]
    {
        windows::probe_wsl_systemd_and_sockets(distro)
    }
    #[cfg(not(target_os = "windows"))]
    {
        stub::probe_wsl_systemd_and_sockets(distro)
    }
}
