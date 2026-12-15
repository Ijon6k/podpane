use std::path::Path;

use podpane_core::model::{HostId, HostProfile, HostStatus, HostTransport, RuntimeKind};

use crate::wsl::{WslState, list_distros};

pub fn discover_local_hosts() -> Vec<HostProfile> {
    let mut hosts = Vec::new();

    if Path::new(r"\\.\pipe\docker_engine").exists() {
        let mut profile = HostProfile::new(
            HostId::new("local-docker-npipe"),
            "Docker Desktop (Windows)",
            RuntimeKind::Docker,
            HostTransport::WindowsNamedPipe {
                pipe_name: r"\\.\pipe\docker_engine".to_string(),
            },
        );
        profile.status = HostStatus::Connected { rtt_ms: Some(1) };
        hosts.push(profile);
    }

    if Path::new(r"\\.\pipe\podman-machine-default").exists() {
        let mut profile = HostProfile::new(
            HostId::new("local-podman-npipe"),
            "Podman Machine",
            RuntimeKind::PodmanRootless,
            HostTransport::WindowsNamedPipe {
                pipe_name: r"\\.\pipe\podman-machine-default".to_string(),
            },
        );
        profile.status = HostStatus::Connected { rtt_ms: Some(1) };
        hosts.push(profile);
    }

    if let Ok(distros) = list_distros() {
        for distro in distros {
            let mut profile = HostProfile::new(
                HostId::new(format!("wsl:{}", distro.name)),
                distro.name.clone(),
                RuntimeKind::Docker,
                HostTransport::WslDistro {
                    distro_name: distro.name,
                    socket_path: "/var/run/docker.sock".to_string(),
                },
            );
            profile.status = match distro.state {
                WslState::Running => HostStatus::SocketInactive,
                _ => HostStatus::Stopped,
            };
            hosts.push(profile);
        }
    }

    hosts
}
