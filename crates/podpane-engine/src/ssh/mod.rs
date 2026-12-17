#[cfg(unix)]
mod agent_unix;
#[cfg(windows)]
mod agent_windows;
pub mod known_hosts;
#[cfg(not(unix))]
mod perms_stub;
#[cfg(unix)]
mod perms_unix;
pub mod session;
pub mod sftp;
pub mod tunnel;

pub use known_hosts::{
    HostKeyStatus, compute_sha256_fingerprint, trust_and_save_host_key, verify_known_hosts_file,
    verify_known_hosts_str,
};
pub use session::{SshConnectConfig, SshReconnectPolicy, SshRuntimeCredentials, SshSession};
pub use tunnel::{ActiveTunnelInfo, PortForwardSpec, TunnelRegistry};
