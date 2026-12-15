use russh::keys::agent::client::AgentClient;
use std::path::Path;
use tokio::net::UnixStream;

pub async fn connect_unix_agent(path: &Path) -> Result<AgentClient<UnixStream>, String> {
    AgentClient::connect_uds(path)
        .await
        .map_err(|e| e.to_string())
}

pub fn check_key_permissions(path: &Path) -> Option<String> {
    super::perms_unix::check_private_key_mode(path)
}
