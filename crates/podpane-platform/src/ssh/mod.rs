pub mod config_parser;
pub mod escape;

#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

use std::path::PathBuf;

pub use config_parser::{SshHostEntry, parse_ssh_config_file, parse_ssh_config_str};
pub use escape::{shell_escape, validate_identifier};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SshAgentEndpoint {
    UnixSocket(PathBuf),
    WindowsNamedPipe(String),
}

pub fn default_ssh_config_path() -> Option<PathBuf> {
    #[cfg(unix)]
    {
        unix::default_ssh_config_path()
    }
    #[cfg(windows)]
    {
        windows::default_ssh_config_path()
    }
}

pub fn ssh_agent_endpoint() -> Option<SshAgentEndpoint> {
    #[cfg(unix)]
    {
        unix::ssh_agent_endpoint()
    }
    #[cfg(windows)]
    {
        windows::ssh_agent_endpoint()
    }
}
