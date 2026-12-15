use std::os::windows::process::CommandExt;
use std::process::Command;

use crate::error::PlatformError;

use super::WslProbeResult;
use super::parser::{
    WslDistroInfo, decode_wsl_output, parse_wsl_conf_systemd, parse_wsl_list_verbose,
};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn run_wsl(args: &[&str]) -> Result<Vec<u8>, PlatformError> {
    let output = Command::new("wsl.exe")
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .output()?;

    if !output.status.success() {
        let stderr = decode_wsl_output(&output.stderr);
        return Err(PlatformError::Wsl(stderr.trim().to_string()));
    }
    Ok(output.stdout)
}

fn validate_distro_exists(distro: &str) -> Result<(), PlatformError> {
    if distro.is_empty() || distro.contains('\0') {
        return Err(PlatformError::InvalidIdentifier(distro.to_string()));
    }
    let known = list_distros()?;
    if known.iter().any(|d| d.name == distro) {
        Ok(())
    } else {
        Err(PlatformError::Wsl(format!("unknown WSL distro '{distro}'")))
    }
}

pub fn list_distros() -> Result<Vec<WslDistroInfo>, PlatformError> {
    let stdout = run_wsl(&["--list", "--verbose"])?;
    Ok(parse_wsl_list_verbose(&stdout))
}

pub fn start_distro(distro: &str) -> Result<(), PlatformError> {
    validate_distro_exists(distro)?;
    let _ = run_wsl(&["-d", distro, "--", "true"])?;
    Ok(())
}

pub fn stop_distro(distro: &str) -> Result<(), PlatformError> {
    validate_distro_exists(distro)?;
    let _ = run_wsl(&["--terminate", distro])?;
    Ok(())
}

pub fn read_wsl_ssh_config(distro: &str) -> Result<Option<String>, PlatformError> {
    validate_distro_exists(distro)?;
    let output = Command::new("wsl.exe")
        .args([
            "-d",
            distro,
            "--",
            "sh",
            "-lc",
            "cat ~/.ssh/config 2>/dev/null",
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output()?;

    if !output.status.success() {
        return Ok(None);
    }
    let content = String::from_utf8_lossy(&output.stdout).into_owned();
    if content.trim().is_empty() {
        Ok(None)
    } else {
        Ok(Some(content))
    }
}

pub fn probe_wsl_systemd_and_sockets(distro: &str) -> Result<WslProbeResult, PlatformError> {
    validate_distro_exists(distro)?;
    let script = concat!(
        "if [ -f /etc/wsl.conf ]; then cat /etc/wsl.conf; fi; ",
        "echo '__PODPANE_SPLIT__'; ",
        "if [ -S /var/run/docker.sock ]; then echo 'DOCKER=1'; else echo 'DOCKER=0'; fi; ",
        "uid=$(id -u); ",
        "if [ -S \"/run/user/$uid/podman/podman.sock\" ]; then ",
        "echo \"PODMAN=/run/user/$uid/podman/podman.sock\"; ",
        "elif [ -S /run/podman/podman.sock ]; then ",
        "echo 'PODMAN=/run/podman/podman.sock'; ",
        "fi"
    );

    let stdout = run_wsl(&["-d", distro, "--", "sh", "-lc", script])?;
    let text = String::from_utf8_lossy(&stdout);
    let (wsl_conf, sockets) = text.split_once("__PODPANE_SPLIT__").unwrap_or((&text, ""));

    let systemd_enabled = parse_wsl_conf_systemd(wsl_conf);
    let mut docker_socket_ready = false;
    let mut podman_socket_path = None;

    for line in sockets.lines() {
        let trimmed = line.trim();
        if trimmed == "DOCKER=1" {
            docker_socket_ready = true;
        } else if let Some(path) = trimmed.strip_prefix("PODMAN=")
            && !path.is_empty()
        {
            podman_socket_path = Some(path.to_string());
        }
    }

    Ok(WslProbeResult {
        distro: distro.to_string(),
        systemd_enabled,
        docker_socket_ready,
        podman_socket_path,
    })
}
