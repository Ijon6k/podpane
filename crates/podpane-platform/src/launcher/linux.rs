use std::io;
use std::path::Path;
use std::process::Command;

use crate::error::PlatformError;

fn spawn_with_fallback(target: &std::ffi::OsStr) -> Result<(), PlatformError> {
    match Command::new("xdg-open").arg(target).spawn() {
        Ok(_) => Ok(()),
        Err(first_err) if first_err.kind() == io::ErrorKind::NotFound => {
            match Command::new("gio").arg("open").arg(target).spawn() {
                Ok(_) => Ok(()),
                Err(second_err) => Err(PlatformError::Io(io::Error::new(
                    second_err.kind(),
                    format!("No desktop opener found (tried xdg-open and gio): {second_err}"),
                ))),
            }
        }
        Err(err) => Err(PlatformError::Io(err)),
    }
}

pub fn open_external_url(url: &str) -> Result<(), PlatformError> {
    spawn_with_fallback(url.as_ref())
}

pub fn reveal_directory(path: &Path) -> Result<(), PlatformError> {
    spawn_with_fallback(path.as_os_str())
}
