#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "windows")]
mod windows;

use podpane_core::model::HostProfile;

pub fn discover_local_hosts() -> Vec<HostProfile> {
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
}
