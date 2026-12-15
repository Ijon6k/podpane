use crate::error::PlatformError;

use super::WslProbeResult;
use super::parser::WslDistroInfo;

pub fn list_distros() -> Result<Vec<WslDistroInfo>, PlatformError> {
    Err(PlatformError::UnsupportedOnOs)
}

pub fn start_distro(_distro: &str) -> Result<(), PlatformError> {
    Err(PlatformError::UnsupportedOnOs)
}

pub fn stop_distro(_distro: &str) -> Result<(), PlatformError> {
    Err(PlatformError::UnsupportedOnOs)
}

pub fn read_wsl_ssh_config(_distro: &str) -> Result<Option<String>, PlatformError> {
    Err(PlatformError::UnsupportedOnOs)
}

pub fn probe_wsl_systemd_and_sockets(_distro: &str) -> Result<WslProbeResult, PlatformError> {
    Err(PlatformError::UnsupportedOnOs)
}
