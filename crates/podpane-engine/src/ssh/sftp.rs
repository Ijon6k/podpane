use std::path::{Component, Path};

use russh_sftp::protocol::OpenFlags;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use crate::error::EngineError;
use crate::ssh::session::SshSession;

pub const MAX_STACK_FILE_BYTES: usize = 512 * 1024;

const ALLOWED_FILENAMES: &[&str] = &["Dockerfile", "Containerfile"];
const ALLOWED_EXTENSIONS: &[&str] = &["yml", "yaml", "env", "md", "txt", "conf", "toml", "json"];

pub fn validate_stack_file_path(root: &str, relative: &str) -> Result<String, EngineError> {
    let trimmed_root = root.trim().trim_end_matches('/');
    if trimmed_root.is_empty() || !trimmed_root.starts_with('/') {
        return Err(EngineError::InvalidInput(
            "stack root must be an absolute remote POSIX path".into(),
        ));
    }

    let rel = relative.trim().trim_start_matches('/');
    if rel.is_empty() {
        return Err(EngineError::InvalidInput(
            "file path cannot be empty".into(),
        ));
    }

    let path = Path::new(rel);
    for comp in path.components() {
        if matches!(
            comp,
            Component::ParentDir | Component::RootDir | Component::Prefix(_)
        ) {
            return Err(EngineError::InvalidInput(format!(
                "path traversal rejected for '{relative}'"
            )));
        }
    }

    let file_name = path
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| EngineError::InvalidInput(format!("invalid filename '{relative}'")))?;

    let ext_allowed = ALLOWED_FILENAMES.contains(&file_name)
        || file_name.starts_with(".env")
        || path.extension().and_then(|e| e.to_str()).is_some_and(|e| {
            ALLOWED_EXTENSIONS
                .iter()
                .any(|allowed| e.eq_ignore_ascii_case(allowed))
        });

    if !ext_allowed {
        return Err(EngineError::InvalidInput(format!(
            "file type '{file_name}' is outside the stack text allowlist"
        )));
    }

    Ok(format!("{trimmed_root}/{rel}"))
}

pub async fn read_remote_stack_file(
    session: &SshSession,
    root: &str,
    relative: &str,
) -> Result<String, EngineError> {
    let remote_path = validate_stack_file_path(root, relative)?;
    let sftp = session.open_sftp_channel().await?;
    let mut file = sftp
        .open_with_flags(&remote_path, OpenFlags::READ)
        .await
        .map_err(|e| EngineError::Ssh(format!("failed to open {remote_path}: {e}")))?;

    let mut buf = Vec::new();
    let mut chunk = [0_u8; 8192];
    loop {
        let n = file
            .read(&mut chunk)
            .await
            .map_err(|e| EngineError::Ssh(format!("failed to read {remote_path}: {e}")))?;
        if n == 0 {
            break;
        }
        if buf.len().saturating_add(n) > MAX_STACK_FILE_BYTES {
            return Err(EngineError::InvalidInput(format!(
                "remote file '{remote_path}' exceeds {} KB editor limit",
                MAX_STACK_FILE_BYTES / 1024
            )));
        }
        buf.extend_from_slice(&chunk[..n]);
    }

    String::from_utf8(buf)
        .map_err(|_| EngineError::InvalidInput(format!("'{remote_path}' is not valid UTF-8 text")))
}

pub async fn write_remote_stack_file(
    session: &SshSession,
    root: &str,
    relative: &str,
    contents: &str,
) -> Result<(), EngineError> {
    if contents.len() > MAX_STACK_FILE_BYTES {
        return Err(EngineError::InvalidInput(format!(
            "content exceeds {} KB stack file limit",
            MAX_STACK_FILE_BYTES / 1024
        )));
    }
    let remote_path = validate_stack_file_path(root, relative)?;
    let tmp_path = format!("{remote_path}.podpane.tmp");
    let sftp = session.open_sftp_channel().await?;

    let mut file = sftp
        .open_with_flags(
            &tmp_path,
            OpenFlags::CREATE | OpenFlags::TRUNCATE | OpenFlags::WRITE,
        )
        .await
        .map_err(|e| EngineError::Ssh(format!("failed to create temp file {tmp_path}: {e}")))?;
    file.write_all(contents.as_bytes())
        .await
        .map_err(|e| EngineError::Ssh(format!("failed to write {tmp_path}: {e}")))?;
    file.flush()
        .await
        .map_err(|e| EngineError::Ssh(format!("failed to flush {tmp_path}: {e}")))?;
    drop(file);

    sftp.rename(&tmp_path, &remote_path)
        .await
        .map_err(|e| EngineError::Ssh(format!("failed to atomically rename {tmp_path}: {e}")))?;
    Ok(())
}
