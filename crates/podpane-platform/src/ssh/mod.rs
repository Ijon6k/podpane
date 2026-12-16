pub mod config_parser;
pub mod escape;

#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

use std::path::{Path, PathBuf};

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

pub fn default_ssh_dir() -> Option<PathBuf> {
    default_ssh_config_path().and_then(|p| p.parent().map(Path::to_path_buf))
}

pub fn expand_tilde_path(raw: &str) -> PathBuf {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed
        .strip_prefix("~/")
        .or_else(|| trimmed.strip_prefix("~\\"))
        && let Some(home) = default_ssh_dir().and_then(|d| d.parent().map(Path::to_path_buf))
    {
        return home.join(rest);
    }
    if trimmed == "~"
        && let Some(home) = default_ssh_dir().and_then(|d| d.parent().map(Path::to_path_buf))
    {
        return home;
    }
    PathBuf::from(trimmed)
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
