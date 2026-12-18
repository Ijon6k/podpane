pub mod parser;

#[cfg(not(target_os = "windows"))]
mod stub;
#[cfg(target_os = "windows")]
mod windows;

use podpane_core::model::RuntimeKind;

use crate::error::PlatformError;

pub use parser::{WslDistroInfo, WslState, parse_wsl_conf_systemd, parse_wsl_list_verbose};

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct WslProbeResult {
    pub distro: String,
    pub systemd_enabled: bool,
    pub docker_socket_ready: bool,
    pub docker_socket_path: Option<String>,
    pub podman_socket_path: Option<String>,
    pub podman_installed: bool,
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
            docker_socket_path: docker_socket_ready.then(|| "/var/run/docker.sock".to_string()),
            podman_socket_path,
            podman_installed: false,
        }
    }

    pub fn with_details(
        mut self,
        docker_socket_path: Option<String>,
        podman_installed: bool,
    ) -> Self {
        self.docker_socket_ready = docker_socket_path.is_some();
        self.docker_socket_path = docker_socket_path;
        self.podman_installed = podman_installed;
        self
    }

    pub fn preferred_socket(&self) -> Option<(&str, RuntimeKind)> {
        if let Some(ref podman_sock) = self.podman_socket_path
            && podman_sock.contains("/run/user/")
        {
            return Some((podman_sock.as_str(), RuntimeKind::PodmanRootless));
        }
        if let Some(ref docker_sock) = self.docker_socket_path {
            return Some((docker_sock.as_str(), RuntimeKind::Docker));
        }
        if self.docker_socket_ready {
            return Some(("/var/run/docker.sock", RuntimeKind::Docker));
        }
        if let Some(ref podman_sock) = self.podman_socket_path {
            return Some((podman_sock.as_str(), RuntimeKind::PodmanRootful));
        }
        None
    }
}

pub fn parse_wsl_probe_output(distro: &str, text: &str) -> WslProbeResult {
    let (wsl_conf, sockets) = text.split_once("__PODPANE_SPLIT__").unwrap_or((text, ""));

    let systemd_enabled = parse_wsl_conf_systemd(wsl_conf);
    let mut podman_rootless_path = None;
    let mut podman_rootful_path = None;
    let mut docker_rootful_path = None;
    let mut docker_rootless_path = None;
    let mut podman_installed = false;

    for line in sockets.lines() {
        let trimmed = line.trim();
        if trimmed == "PODMAN_BIN=1" {
            podman_installed = true;
        } else if trimmed == "DOCKER=1" {
            docker_rootful_path = Some("/var/run/docker.sock".to_string());
        } else if let Some(path) = trimmed.strip_prefix("DOCKER_ROOTFUL=")
            && !path.is_empty()
        {
            docker_rootful_path = Some(path.to_string());
        } else if let Some(path) = trimmed.strip_prefix("DOCKER_ROOTLESS=")
            && !path.is_empty()
        {
            docker_rootless_path = Some(path.to_string());
        } else if let Some(path) = trimmed.strip_prefix("PODMAN_ROOTLESS=")
            && !path.is_empty()
        {
            podman_rootless_path = Some(path.to_string());
        } else if let Some(path) = trimmed.strip_prefix("PODMAN_ROOTFUL=")
            && !path.is_empty()
        {
            podman_rootful_path = Some(path.to_string());
        } else if let Some(path) = trimmed.strip_prefix("PODMAN=")
            && !path.is_empty()
        {
            if path.contains("/run/user/") {
                podman_rootless_path = Some(path.to_string());
            } else {
                podman_rootful_path = Some(path.to_string());
            }
        }
    }

    let docker_socket_path = docker_rootful_path.or(docker_rootless_path);
    let podman_socket_path = podman_rootless_path.or(podman_rootful_path);
    let docker_socket_ready = docker_socket_path.is_some();

    WslProbeResult {
        distro: distro.to_string(),
        systemd_enabled,
        docker_socket_ready,
        docker_socket_path,
        podman_socket_path,
        podman_installed,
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

pub fn distro_state(distro: &str) -> Result<Option<WslState>, PlatformError> {
    #[cfg(target_os = "windows")]
    {
        windows::distro_state(distro)
    }
    #[cfg(not(target_os = "windows"))]
    {
        stub::distro_state(distro)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wsl_probe_prioritizes_rootless_podman_then_docker_then_rootful_podman() {
        let out_all = "[boot]\nsystemd=true\n__PODPANE_SPLIT__\nPODMAN_BIN=1\nPODMAN_ROOTLESS=/run/user/1000/podman/podman.sock\nDOCKER_ROOTFUL=/var/run/docker.sock\nDOCKER_ROOTLESS=/run/user/1000/docker.sock\nPODMAN_ROOTFUL=/run/podman/podman.sock\n";
        let res_all = parse_wsl_probe_output("FedoraLinux-44", out_all);
        assert!(res_all.systemd_enabled);
        assert!(res_all.podman_installed);
        assert_eq!(
            res_all.preferred_socket(),
            Some((
                "/run/user/1000/podman/podman.sock",
                RuntimeKind::PodmanRootless
            ))
        );

        let out_docker = "__PODPANE_SPLIT__\nPODMAN_BIN=1\nDOCKER_ROOTFUL=/var/run/docker.sock\nPODMAN_ROOTFUL=/run/podman/podman.sock\n";
        let res_docker = parse_wsl_probe_output("Ubuntu", out_docker);
        assert_eq!(
            res_docker.preferred_socket(),
            Some(("/var/run/docker.sock", RuntimeKind::Docker))
        );

        let out_docker_rootless = "__PODPANE_SPLIT__\nDOCKER_ROOTLESS=/run/user/1000/docker.sock\nPODMAN_ROOTFUL=/run/podman/podman.sock\n";
        let res_rootless_docker = parse_wsl_probe_output("Ubuntu", out_docker_rootless);
        assert_eq!(
            res_rootless_docker.preferred_socket(),
            Some(("/run/user/1000/docker.sock", RuntimeKind::Docker))
        );

        let out_rootful =
            "__PODPANE_SPLIT__\nPODMAN_BIN=1\nPODMAN_ROOTFUL=/run/podman/podman.sock\n";
        let res_rootful = parse_wsl_probe_output("Fedora", out_rootful);
        assert_eq!(
            res_rootful.preferred_socket(),
            Some(("/run/podman/podman.sock", RuntimeKind::PodmanRootful))
        );
    }
}
