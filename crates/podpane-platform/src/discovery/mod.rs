#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "windows")]
mod windows;

use std::collections::HashSet;
use std::path::PathBuf;

use podpane_core::model::{HostId, HostProfile, HostTransport, RuntimeKind};

pub fn discover_local_hosts() -> Vec<HostProfile> {
    let mut hosts = discover_env_hosts();
    let mut seen_endpoints: HashSet<String> = hosts.iter().filter_map(endpoint_identity).collect();

    let os_hosts = {
        #[cfg(target_os = "windows")]
        {
            windows::discover_local_hosts()
        }
        #[cfg(target_os = "macos")]
        {
            macos::discover_local_hosts()
        }
        #[cfg(target_os = "linux")]
        {
            linux::discover_local_hosts()
        }
        #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
        {
            Vec::new()
        }
    };

    for host in os_hosts {
        let key = endpoint_identity(&host);
        if key
            .as_ref()
            .is_none_or(|k| seen_endpoints.insert(k.clone()))
        {
            hosts.push(host);
        }
    }

    hosts
}

fn endpoint_identity(host: &HostProfile) -> Option<String> {
    match &host.transport {
        HostTransport::LocalUnixSocket { path } => Some(format!("unix:{}", path.display())),
        HostTransport::WindowsNamedPipe { pipe_name } => {
            Some(format!("npipe:{}", pipe_name.to_ascii_lowercase()))
        }
        HostTransport::WslDistro {
            distro_name,
            socket_path,
        } => Some(format!("wsl:{distro_name}:{socket_path}")),
        HostTransport::RemoteSsh { .. } => None,
    }
}

pub fn discover_env_hosts() -> Vec<HostProfile> {
    let mut hosts = Vec::new();
    for env_name in ["CONTAINER_HOST", "DOCKER_HOST"] {
        if let Ok(raw) = std::env::var(env_name)
            && let Some(host) = parse_env_host_uri(env_name, &raw)
            && !hosts
                .iter()
                .any(|existing| endpoint_identity(existing) == endpoint_identity(&host))
        {
            hosts.push(host);
        }
    }
    hosts
}

pub fn parse_env_host_uri(env_name: &str, raw_uri: &str) -> Option<HostProfile> {
    let trimmed = raw_uri.trim();
    if trimmed.is_empty() {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    let slug = env_name.to_ascii_lowercase();

    if lower.starts_with("unix://") {
        let raw_path = trimmed
            .get(7..)
            .unwrap_or_default()
            .split('?')
            .next()
            .unwrap_or_default();
        if raw_path.is_empty() {
            return None;
        }
        let path = PathBuf::from(raw_path);
        let runtime = if raw_path.to_ascii_lowercase().contains("podman") {
            if raw_path.contains("/run/user/") {
                RuntimeKind::PodmanRootless
            } else {
                RuntimeKind::PodmanRootful
            }
        } else {
            RuntimeKind::Docker
        };
        let label = if runtime == RuntimeKind::PodmanRootless {
            format!("{env_name} (Podman Rootless)")
        } else {
            format!("{env_name} Socket")
        };
        return Some(HostProfile::new(
            HostId::new(format!("env-{slug}")),
            label,
            runtime,
            HostTransport::LocalUnixSocket { path },
        ));
    }

    if lower.starts_with("npipe://") {
        let rest = trimmed.get(8..).unwrap_or_default().trim();
        if rest.is_empty() {
            return None;
        }
        let normalized = rest.replace('/', "\\");
        let pipe_name = if normalized.starts_with(r"\\.\pipe\") {
            normalized
        } else if let Some(after) = normalized.strip_prefix(r".\pipe\") {
            format!(r"\\.\pipe\{after}")
        } else {
            format!(r"\\.\pipe\{}", normalized.trim_start_matches('\\'))
        };
        let runtime = if pipe_name.to_ascii_lowercase().contains("podman") {
            RuntimeKind::PodmanRootless
        } else {
            RuntimeKind::Docker
        };
        return Some(HostProfile::new(
            HostId::new(format!("env-{slug}")),
            format!("{env_name} Pipe"),
            runtime,
            HostTransport::WindowsNamedPipe { pipe_name },
        ));
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_env_host_uri_supports_unix_and_npipe() {
        let podman =
            parse_env_host_uri("CONTAINER_HOST", "unix:///run/user/1000/podman/podman.sock")
                .unwrap();
        assert_eq!(podman.runtime, RuntimeKind::PodmanRootless);
        assert!(podman.label.contains("Podman Rootless"));
        assert_eq!(
            podman.transport,
            HostTransport::LocalUnixSocket {
                path: PathBuf::from("/run/user/1000/podman/podman.sock")
            }
        );

        let docker = parse_env_host_uri("DOCKER_HOST", "unix:///var/run/docker.sock").unwrap();
        assert_eq!(docker.runtime, RuntimeKind::Docker);

        let pipe = parse_env_host_uri("DOCKER_HOST", "npipe:////./pipe/docker_engine").unwrap();
        assert_eq!(
            pipe.transport,
            HostTransport::WindowsNamedPipe {
                pipe_name: r"\\.\pipe\docker_engine".to_string()
            }
        );

        assert!(parse_env_host_uri("DOCKER_HOST", "tcp://127.0.0.1:2375").is_none());
        assert!(parse_env_host_uri("DOCKER_HOST", "").is_none());
    }
}
