use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::Command;

use crate::error::PlatformError;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub fn open_external_url(url: &str) -> Result<(), PlatformError> {
    Command::new("rundll32.exe")
        .args(["url.dll,FileProtocolHandler", url])
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()?;
    Ok(())
}

pub fn reveal_directory(path: &Path) -> Result<(), PlatformError> {
    Command::new("explorer.exe").arg(path).spawn()?;
    Ok(())
}
