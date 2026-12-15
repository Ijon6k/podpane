use crate::model::{QuadletKind, SystemdScope};

pub fn quadlet_to_systemd_service(file_name: &str) -> Option<(QuadletKind, String)> {
    let trimmed = file_name.trim();
    if trimmed.is_empty() || trimmed.contains('/') || trimmed.contains('\\') {
        return None;
    }

    if let Some(stem) = trimmed.strip_suffix(".container") {
        if stem.is_empty() {
            return None;
        }
        return Some((QuadletKind::Container, format!("{stem}.service")));
    }
    if let Some(stem) = trimmed.strip_suffix(".pod") {
        if stem.is_empty() {
            return None;
        }
        return Some((QuadletKind::Pod, format!("{stem}-pod.service")));
    }
    if let Some(stem) = trimmed.strip_suffix(".network") {
        if stem.is_empty() {
            return None;
        }
        return Some((QuadletKind::Network, format!("{stem}-network.service")));
    }
    if let Some(stem) = trimmed.strip_suffix(".volume") {
        if stem.is_empty() {
            return None;
        }
        return Some((QuadletKind::Volume, format!("{stem}-volume.service")));
    }
    if let Some(stem) = trimmed.strip_suffix(".kube") {
        if stem.is_empty() {
            return None;
        }
        return Some((QuadletKind::Kube, format!("{stem}.service")));
    }
    None
}

pub const fn quadlet_directory(scope: SystemdScope) -> &'static str {
    match scope {
        SystemdScope::UserRootless => "~/.config/containers/systemd",
        SystemdScope::SystemRootful => "/etc/containers/systemd",
    }
}
