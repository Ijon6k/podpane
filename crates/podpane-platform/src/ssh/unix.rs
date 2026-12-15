use std::path::PathBuf;

use super::SshAgentEndpoint;

pub fn default_ssh_config_path() -> Option<PathBuf> {
    let home = std::env::var_os("HOME")?;
    Some(PathBuf::from(home).join(".ssh").join("config"))
}

pub fn ssh_agent_endpoint() -> Option<SshAgentEndpoint> {
    let sock = std::env::var_os("SSH_AUTH_SOCK")?;
    if sock.is_empty() {
        return None;
    }
    Some(SshAgentEndpoint::UnixSocket(PathBuf::from(sock)))
}
