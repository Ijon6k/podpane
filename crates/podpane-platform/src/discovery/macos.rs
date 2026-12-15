use std::path::PathBuf;

use podpane_core::model::{HostId, HostProfile, HostTransport, RuntimeKind};

pub fn discover_local_hosts() -> Vec<HostProfile> {
    let mut hosts = Vec::new();
    let home = std::env::var_os("HOME").map(PathBuf::from);

    if let Some(home_dir) = &home {
        let orbstack = home_dir.join(".orbstack/run/docker.sock");
        if orbstack.exists() {
            hosts.push(HostProfile::new(
                HostId::new("macos-orbstack"),
                "OrbStack",
                RuntimeKind::Docker,
                HostTransport::LocalUnixSocket { path: orbstack },
            ));
        }

        let colima = home_dir.join(".colima/default/docker.sock");
        if colima.exists() {
            hosts.push(HostProfile::new(
                HostId::new("macos-colima"),
                "Colima",
                RuntimeKind::Docker,
                HostTransport::LocalUnixSocket { path: colima },
            ));
        }

        let lima_dir = home_dir.join(".lima");
        if let Ok(entries) = std::fs::read_dir(lima_dir) {
            for entry in entries.flatten() {
                let sock = entry.path().join("sock/docker.sock");
                if sock.exists() {
                    let name = entry.file_name().to_string_lossy().into_owned();
                    hosts.push(HostProfile::new(
                        HostId::new(format!("macos-lima-{name}")),
                        format!("Lima ({name})"),
                        RuntimeKind::Docker,
                        HostTransport::LocalUnixSocket { path: sock },
                    ));
                }
            }
        }

        let podman_sock = home_dir.join(".local/share/containers/podman/machine/podman.sock");
        if podman_sock.exists() {
            hosts.push(HostProfile::new(
                HostId::new("macos-podman-machine"),
                "Podman Machine",
                RuntimeKind::PodmanRootless,
                HostTransport::LocalUnixSocket { path: podman_sock },
            ));
        }
    }

    let docker_var = PathBuf::from("/var/run/docker.sock");
    if docker_var.exists() {
        hosts.push(HostProfile::new(
            HostId::new("macos-docker"),
            "Docker Desktop",
            RuntimeKind::Docker,
            HostTransport::LocalUnixSocket { path: docker_var },
        ));
    }

    hosts
}
