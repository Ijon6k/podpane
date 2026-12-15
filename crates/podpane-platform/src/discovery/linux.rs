use std::path::PathBuf;

use podpane_core::model::{HostId, HostProfile, HostTransport, RuntimeKind};

pub fn discover_local_hosts() -> Vec<HostProfile> {
    let mut hosts = Vec::new();
    let xdg_runtime = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from);

    if let Some(runtime_dir) = &xdg_runtime {
        let rootless_podman = runtime_dir.join("podman/podman.sock");
        if rootless_podman.exists() {
            hosts.push(HostProfile::new(
                HostId::new("linux-podman-rootless"),
                "Local Linux (Podman Rootless)",
                RuntimeKind::PodmanRootless,
                HostTransport::LocalUnixSocket {
                    path: rootless_podman,
                },
            ));
        }

        let rootless_docker = runtime_dir.join("docker.sock");
        if rootless_docker.exists() {
            hosts.push(HostProfile::new(
                HostId::new("linux-docker-rootless"),
                "Local Linux (Docker Rootless)",
                RuntimeKind::Docker,
                HostTransport::LocalUnixSocket {
                    path: rootless_docker,
                },
            ));
        }
    }

    let docker_sock = PathBuf::from("/var/run/docker.sock");
    if docker_sock.exists() {
        hosts.push(HostProfile::new(
            HostId::new("linux-docker"),
            "Local Linux (Docker)",
            RuntimeKind::Docker,
            HostTransport::LocalUnixSocket { path: docker_sock },
        ));
    }

    let rootful_podman = PathBuf::from("/run/podman/podman.sock");
    if rootful_podman.exists() {
        hosts.push(HostProfile::new(
            HostId::new("linux-podman-rootful"),
            "Local Linux (Podman)",
            RuntimeKind::PodmanRootful,
            HostTransport::LocalUnixSocket {
                path: rootful_podman,
            },
        ));
    }

    hosts
}
