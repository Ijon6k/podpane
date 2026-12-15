use std::path::Path;
use std::process::Command;

use crate::error::PlatformError;

pub fn open_external_url(url: &str) -> Result<(), PlatformError> {
    Command::new("xdg-open").arg(url).spawn()?;
    Ok(())
}

pub fn reveal_directory(path: &Path) -> Result<(), PlatformError> {
    Command::new("xdg-open").arg(path).spawn()?;
    Ok(())
}
