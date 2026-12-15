use std::path::PathBuf;

use super::SshAgentEndpoint;

pub fn default_ssh_config_path() -> Option<PathBuf> {
    let profile = std::env::var_os("USERPROFILE")?;
    Some(PathBuf::from(profile).join(".ssh").join("config"))
}

pub fn ssh_agent_endpoint() -> Option<SshAgentEndpoint> {
    if let Some(sock) = std::env::var_os("SSH_AUTH_SOCK")
        && !sock.is_empty()
    {
        return Some(SshAgentEndpoint::WindowsNamedPipe(
            sock.to_string_lossy().into_owned(),
        ));
    }
    Some(SshAgentEndpoint::WindowsNamedPipe(
        r"\\.\pipe\openssh-ssh-agent".to_string(),
    ))
}
