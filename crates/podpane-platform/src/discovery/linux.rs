use std::collections::HashSet;
use std::os::unix::fs::MetadataExt;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};

use podpane_core::model::{
    DiagnosticError, HostId, HostProfile, HostStatus, HostTransport, RuntimeKind,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SocketAccess {
    Accessible,
    PermissionDenied,
    Unavailable,
}

fn current_uid() -> Option<u32> {
    std::fs::metadata("/proc/self").ok().map(|m| m.uid())
}

fn resolve_runtime_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(xdg) = std::env::var_os("XDG_RUNTIME_DIR")
        && !xdg.is_empty()
    {
        dirs.push(PathBuf::from(xdg));
    }
    if let Some(uid) = current_uid() {
        let fallback = PathBuf::from(format!("/run/user/{uid}"));
        if !dirs.contains(&fallback) {
            dirs.push(fallback);
        }
    }
    dirs
}

fn check_unix_socket(path: &Path) -> SocketAccess {
    if !path.exists() {
        return SocketAccess::Unavailable;
    }
    match UnixStream::connect(path) {
        Ok(_) => SocketAccess::Accessible,
        Err(err) if err.kind() == std::io::ErrorKind::PermissionDenied => {
            SocketAccess::PermissionDenied
        }
        Err(_) => SocketAccess::Unavailable,
    }
}

pub fn discover_local_hosts() -> Vec<HostProfile> {
    let mut candidates: Vec<(HostId, String, RuntimeKind, PathBuf)> = Vec::new();
    let runtime_dirs = resolve_runtime_dirs();

    // Prioritize Rootless Podman first on Linux desktops.
    for runtime_dir in &runtime_dirs {
        candidates.push((
            HostId::new("linux-podman-rootless"),
            "Local Linux (Podman Rootless)".to_string(),
            RuntimeKind::PodmanRootless,
            runtime_dir.join("podman/podman.sock"),
        ));
    }

    candidates.push((
        HostId::new("linux-docker"),
        "Local Linux (Docker)".to_string(),
        RuntimeKind::Docker,
        PathBuf::from("/var/run/docker.sock"),
    ));

    for runtime_dir in &runtime_dirs {
        candidates.push((
            HostId::new("linux-docker-rootless"),
            "Local Linux (Docker Rootless)".to_string(),
            RuntimeKind::Docker,
            runtime_dir.join("docker.sock"),
        ));
    }

    candidates.push((
        HostId::new("linux-podman-rootful"),
        "Local Linux (Podman)".to_string(),
        RuntimeKind::PodmanRootful,
        PathBuf::from("/run/podman/podman.sock"),
    ));

    let mut hosts = Vec::new();
    let mut seen_canonical = HashSet::new();
    let mut first_permission_denied: Option<(HostId, String, RuntimeKind, PathBuf)> = None;

    for (id, label, runtime, path) in candidates {
        match check_unix_socket(&path) {
            SocketAccess::Accessible => {
                let canon = std::fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
                if seen_canonical.insert(canon) {
                    hosts.push(HostProfile::new(
                        id,
                        label,
                        runtime,
                        HostTransport::LocalUnixSocket { path },
                    ));
                }
            }
            SocketAccess::PermissionDenied => {
                if first_permission_denied.is_none() {
                    first_permission_denied = Some((id, label, runtime, path));
                }
            }
            SocketAccess::Unavailable => {}
        }
    }

    // If no accessible socket exists, surface an actionable diagnostic host rather than leaving
    // the UI completely blank (e.g. podman.socket inactive or /var/run/docker.sock EACCES symlink).
    if hosts.is_empty() {
        if let Some((id, label, runtime, path)) = first_permission_denied {
            let endpoint = path.display().to_string();
            let is_podman_link = std::fs::read_link(&path)
                .map(|target| target.to_string_lossy().contains("podman"))
                .unwrap_or(false)
                || endpoint.contains("podman");
            let mut diag = DiagnosticError::new(
                "LINUX_SOCKET_PERMISSION",
                if is_podman_link {
                    "Rootful Podman socket permission denied (enable rootless podman.socket)"
                } else {
                    "Local container socket permission denied"
                },
                &label,
                &endpoint,
                format!("Permission denied accessing {endpoint}"),
            )
            .with_retryable(true);
            diag = diag.with_suggested_fix(if is_podman_link {
                "systemctl --user enable --now podman.socket"
            } else {
                "sudo usermod -aG docker $USER && newgrp docker"
            });
            let mut profile =
                HostProfile::new(id, label, runtime, HostTransport::LocalUnixSocket { path });
            profile.status = HostStatus::Error(diag);
            hosts.push(profile);
        } else if let Some(runtime_dir) = runtime_dirs.into_iter().next() {
            let rootless_sock = runtime_dir.join("podman/podman.sock");
            let mut profile = HostProfile::new(
                HostId::new("linux-podman-rootless"),
                "Local Linux (Podman Rootless)",
                RuntimeKind::PodmanRootless,
                HostTransport::LocalUnixSocket {
                    path: rootless_sock,
                },
            );
            profile.status = HostStatus::SocketInactive;
            hosts.push(profile);
        }
    }

    hosts
}
