use std::io::Write;
use std::os::windows::process::CommandExt;
use std::process::{Command, Stdio};
use std::time::Duration;

use crate::error::PlatformError;

use super::parser::{WslDistroInfo, decode_wsl_output, parse_wsl_list_verbose};
use super::{WslProbeResult, parse_wsl_probe_output};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const COLD_START_POLL_ATTEMPTS: usize = 14;
const COLD_START_POLL_INTERVAL: Duration = Duration::from_millis(250);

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

fn run_wsl_script_stdin(distro: &str, script: &str) -> Result<Vec<u8>, PlatformError> {
    let mut child = Command::new("wsl.exe")
        .args(["-d", distro, "-e", "sh", "-s"])
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;

    if let Some(mut stdin) = child.stdin.take() {
        // Ensure pure LF line endings so POSIX sh never trips on CRLF.
        let clean = script.replace('\r', "");
        stdin.write_all(clean.as_bytes())?;
        if !clean.ends_with('\n') {
            stdin.write_all(b"\n")?;
        }
    }

    let output = child.wait_with_output()?;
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
    let _ = run_wsl(&["-d", distro, "-e", "true"])?;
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
            "-e",
            "sh",
            "-c",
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

const SOCKET_PROBE_SNIPPET: &str = "\
if command -v podman >/dev/null 2>&1; then echo PODMAN_BIN=1; else echo PODMAN_BIN=0; fi
uid=$(id -u)
if [ -S \"/run/user/$uid/podman/podman.sock\" ] && [ -r \"/run/user/$uid/podman/podman.sock\" ] && [ -w \"/run/user/$uid/podman/podman.sock\" ]; then
  echo \"PODMAN_ROOTLESS=/run/user/$uid/podman/podman.sock\"
fi
if [ -S /var/run/docker.sock ] && [ -r /var/run/docker.sock ] && [ -w /var/run/docker.sock ]; then
  echo DOCKER_ROOTFUL=/var/run/docker.sock
fi
if [ -S \"/run/user/$uid/docker.sock\" ] && [ -r \"/run/user/$uid/docker.sock\" ] && [ -w \"/run/user/$uid/docker.sock\" ]; then
  echo \"DOCKER_ROOTLESS=/run/user/$uid/docker.sock\"
fi
if [ -S /run/podman/podman.sock ] && [ -r /run/podman/podman.sock ] && [ -w /run/podman/podman.sock ]; then
  echo PODMAN_ROOTFUL=/run/podman/podman.sock
fi
";

pub fn probe_wsl_systemd_and_sockets(distro: &str) -> Result<WslProbeResult, PlatformError> {
    validate_distro_exists(distro)?;
    let full_script = format!(
        "if [ -f /etc/wsl.conf ]; then cat /etc/wsl.conf; fi\necho __PODPANE_SPLIT__\n{SOCKET_PROBE_SNIPPET}"
    );

    let stdout = run_wsl_script_stdin(distro, &full_script)?;
    let mut result = parse_wsl_probe_output(distro, &String::from_utf8_lossy(&stdout));

    // Cold-start polling: when systemd=true wakes from Stopped, user@<uid>.service
    // may take 1-3s before creating /run/user/<uid>/podman/podman.sock.
    if result.systemd_enabled && result.preferred_socket().is_none() {
        let retry_script = format!("echo __PODPANE_SPLIT__\n{SOCKET_PROBE_SNIPPET}");
        for _ in 0..COLD_START_POLL_ATTEMPTS {
            std::thread::sleep(COLD_START_POLL_INTERVAL);
            if let Ok(poll_out) = run_wsl_script_stdin(distro, &retry_script) {
                let mut polled =
                    parse_wsl_probe_output(distro, &String::from_utf8_lossy(&poll_out));
                polled.systemd_enabled = true;
                if polled.preferred_socket().is_some() {
                    result = polled;
                    break;
                }
                result.podman_installed = result.podman_installed || polled.podman_installed;
            }
        }
    }

    Ok(result)
}
