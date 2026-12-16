use std::collections::HashSet;
use std::path::PathBuf;

use podpane_core::model::{HostId, HostProfile, HostTransport, RuntimeKind};

fn push_unique_socket(
    hosts: &mut Vec<HostProfile>,
    seen: &mut HashSet<PathBuf>,
    id: impl Into<String>,
    label: impl Into<String>,
    runtime: RuntimeKind,
    path: PathBuf,
) {
    if !path.exists() {
        return;
    }
    let canon = std::fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
    if !seen.insert(canon) {
        return;
    }
    hosts.push(HostProfile::new(
        HostId::new(id),
        label,
        runtime,
        HostTransport::LocalUnixSocket { path },
    ));
}

pub fn discover_local_hosts() -> Vec<HostProfile> {
    let mut hosts = Vec::new();
    let mut seen = HashSet::new();
    let home = std::env::var_os("HOME").map(PathBuf::from);

    if let Some(home_dir) = &home {
        push_unique_socket(
            &mut hosts,
            &mut seen,
            "macos-docker-user",
            "Docker Desktop",
            RuntimeKind::Docker,
            home_dir.join(".docker/run/docker.sock"),
        );

        push_unique_socket(
            &mut hosts,
            &mut seen,
            "macos-orbstack",
            "OrbStack",
            RuntimeKind::Docker,
            home_dir.join(".orbstack/run/docker.sock"),
        );

        push_unique_socket(
            &mut hosts,
            &mut seen,
            "macos-rancher-desktop",
            "Rancher Desktop",
            RuntimeKind::Docker,
            home_dir.join(".rd/docker.sock"),
        );

        push_unique_socket(
            &mut hosts,
            &mut seen,
            "macos-colima",
            "Colima",
            RuntimeKind::Docker,
            home_dir.join(".colima/default/docker.sock"),
        );

        let lima_dir = home_dir.join(".lima");
        if let Ok(entries) = std::fs::read_dir(lima_dir) {
            for entry in entries.flatten() {
                let sock = entry.path().join("sock/docker.sock");
                let name = entry.file_name().to_string_lossy().into_owned();
                push_unique_socket(
                    &mut hosts,
                    &mut seen,
                    format!("macos-lima-{name}"),
                    format!("Lima ({name})"),
                    RuntimeKind::Docker,
                    sock,
                );
            }
        }

        // Podman Machine v4 & v5+ (applehv, libkrun, qemu) socket paths.
        for (suffix, rel) in [
            (
                "default",
                ".local/share/containers/podman/machine/podman.sock",
            ),
            (
                "applehv",
                ".local/share/containers/podman/machine/applehv/podman.sock",
            ),
            (
                "libkrun",
                ".local/share/containers/podman/machine/libkrun/podman.sock",
            ),
            (
                "qemu",
                ".local/share/containers/podman/machine/qemu/podman.sock",
            ),
        ] {
            push_unique_socket(
                &mut hosts,
                &mut seen,
                if suffix == "default" {
                    "macos-podman-machine".to_string()
                } else {
                    format!("macos-podman-machine-{suffix}")
                },
                "Podman Machine",
                RuntimeKind::PodmanRootless,
                home_dir.join(rel),
            );
        }
    }

    push_unique_socket(
        &mut hosts,
        &mut seen,
        "macos-docker",
        "Docker Desktop",
        RuntimeKind::Docker,
        PathBuf::from("/var/run/docker.sock"),
    );

    hosts
}
