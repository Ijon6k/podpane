use podpane_core::model::DiagnosticError;
use podpane_platform::wsl::WslProbeResult;

pub fn diagnose_error(
    host_label: &str,
    endpoint: &str,
    raw_error: &str,
    wsl_probe: Option<&WslProbeResult>,
    ssh_user: Option<&str>,
) -> DiagnosticError {
    let lower = raw_error.to_ascii_lowercase();
    let endpoint_lower = endpoint.to_ascii_lowercase();

    if endpoint_lower.starts_with("wsl://") || wsl_probe.is_some() {
        if lower.contains("stopped") || lower.contains("not running") {
            let distro = wsl_probe.map(|p| p.distro.as_str()).unwrap_or(host_label);
            return DiagnosticError::new(
                "WSL_DISTRO_STOPPED",
                format!("WSL2 distro '{distro}' is stopped"),
                host_label,
                endpoint,
                raw_error,
            )
            .with_suggested_fix(format!("wsl.exe -d {distro} -- true"))
            .with_retryable(true);
        }

        if let Some(probe) = wsl_probe {
            if !probe.systemd_enabled {
                return DiagnosticError::new(
                    "WSL_SYSTEMD_DISABLED",
                    "WSL2 systemd boot is disabled",
                    host_label,
                    endpoint,
                    raw_error,
                )
                .with_suggested_fix(
                    "printf '[boot]\\nsystemd=true\\n' | sudo tee -a /etc/wsl.conf && wsl.exe --shutdown",
                )
                .with_retryable(true);
            }

            if probe.preferred_socket().is_none()
                && (probe.podman_installed
                    || endpoint_lower.contains("podman.sock")
                    || lower.contains("podman"))
            {
                return DiagnosticError::new(
                    "WSL_PODMAN_SOCKET_INACTIVE",
                    "WSL2 Podman user socket is inactive",
                    host_label,
                    endpoint,
                    raw_error,
                )
                .with_suggested_fix("systemctl --user enable --now podman.socket")
                .with_retryable(true);
            }
        } else if (lower.contains("enoent") || lower.contains("connection refused"))
            && endpoint_lower.contains("podman.sock")
        {
            return DiagnosticError::new(
                "WSL_PODMAN_SOCKET_INACTIVE",
                "WSL2 Podman user socket is inactive",
                host_label,
                endpoint,
                raw_error,
            )
            .with_suggested_fix("systemctl --user enable --now podman.socket")
            .with_retryable(true);
        }
    }

    let is_ssh = ssh_user.is_some() || endpoint_lower.starts_with("ssh://");
    let is_permission_denied = lower.contains("os error 13")
        || lower.contains("eacces")
        || lower.contains("permission denied");

    if is_ssh {
        if lower.contains("authenticationfailed")
            || lower.contains("authentication rejected")
            || lower.contains("publickey")
            || lower.contains("auth failed")
        {
            return DiagnosticError::new(
                "SSH_AUTH_FAILED",
                "SSH authentication rejected",
                host_label,
                endpoint,
                raw_error,
            )
            .with_suggested_fix("Inspect SSH Agent or IdentityFile in Settings -> Safety & SSH")
            .with_retryable(true);
        }

        if is_permission_denied {
            let user = ssh_user.unwrap_or("$USER");
            return DiagnosticError::new(
                "SSH_SOCKET_PERMISSION",
                "Remote container socket permission denied",
                host_label,
                endpoint,
                raw_error,
            )
            .with_suggested_fix(format!("sudo usermod -aG docker {user}"))
            .with_retryable(true);
        }
    }

    if is_permission_denied && endpoint_lower.contains("docker.sock") {
        return DiagnosticError::new(
            "DOCKER_SOCKET_PERMISSION",
            "Local Docker socket permission denied",
            host_label,
            endpoint,
            raw_error,
        )
        .with_suggested_fix("sudo usermod -aG docker $USER && newgrp docker")
        .with_retryable(true);
    }

    DiagnosticError::new(
        "ENGINE_CONNECTION_FAILED",
        "Engine socket unavailable",
        host_label,
        endpoint,
        raw_error,
    )
    .with_retryable(true)
}
