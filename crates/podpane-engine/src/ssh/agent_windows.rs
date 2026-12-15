use std::path::Path;

use russh::keys::agent::client::AgentClient;
use tokio::net::windows::named_pipe::NamedPipeClient;

pub async fn connect_windows_agent(pipe: &str) -> Result<AgentClient<NamedPipeClient>, String> {
    AgentClient::connect_named_pipe(pipe)
        .await
        .map_err(|e| e.to_string())
}

pub fn check_key_permissions(_path: &Path) -> Option<String> {
    None
}
