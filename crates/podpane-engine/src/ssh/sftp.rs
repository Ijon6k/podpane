use std::path::{Component, Path};

use russh_sftp::protocol::OpenFlags;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use crate::error::EngineError;
use crate::host_fs::{
    HostDirEntry, HostDirectoryListing, HostFileMeta, HostStackWorkspace, HostWorkspaceFile,
    MAX_DIR_ENTRIES, MAX_STACK_TEXT_FILE_BYTES, StackFileGuardrail, classify_stack_file,
    is_allowed_stack_text_file, posix_join, posix_parent_path, sort_dir_entries_and_files,
    sort_workspace_files, validate_host_dir_path, validate_remote_entry_name,
    validate_stack_file_name,
};
use crate::ssh::session::SshSession;

const COMPOSE_CANDIDATES: &[&str] = &[
    "compose.yml",
    "compose.yaml",
    "docker-compose.yml",
    "docker-compose.yaml",
];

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

    validate_remote_entry_name(file_name)?;
    if !is_allowed_stack_text_file(file_name) {
        return Err(EngineError::InvalidInput(format!(
            "file type '{file_name}' is outside the stack text allowlist"
        )));
    }

    Ok(format!("{trimmed_root}/{rel}"))
}

async fn resolve_sftp_dir(
    sftp: &russh_sftp::client::SftpSession,
    dir_path: Option<&str>,
) -> Result<String, EngineError> {
    let target = match dir_path.map(str::trim).filter(|s| !s.is_empty()) {
        None | Some("~") => ".".to_string(),
        Some(p) if p.starts_with("~/") => {
            let rest = validate_host_dir_path(&p[2..])?;
            let home = sftp
                .canonicalize(".")
                .await
                .map_err(|e| EngineError::Ssh(format!("SFTP failed resolving home dir: {e}")))?;
            posix_join(&home, &rest)
        }
        Some(p) => validate_host_dir_path(p)?,
    };

    sftp.canonicalize(&target)
        .await
        .map_err(|e| EngineError::Ssh(format!("SFTP directory not found '{target}': {e}")))
}

async fn ensure_sftp_dir_all(
    sftp: &russh_sftp::client::SftpSession,
    dir_path: &str,
) -> Result<String, EngineError> {
    let valid = validate_host_dir_path(dir_path)?;
    let expanded = if valid == "~" {
        sftp.canonicalize(".")
            .await
            .map_err(|e| EngineError::Ssh(format!("SFTP failed resolving home dir: {e}")))?
    } else if let Some(rest) = valid.strip_prefix("~/") {
        let home = sftp
            .canonicalize(".")
            .await
            .map_err(|e| EngineError::Ssh(format!("SFTP failed resolving home dir: {e}")))?;
        posix_join(&home, rest)
    } else {
        valid
    };

    let absolute = expanded.starts_with('/');
    let parts: Vec<&str> = expanded.split('/').filter(|p| !p.is_empty()).collect();
    let mut cur = if absolute {
        String::new()
    } else {
        sftp.canonicalize(".").await.unwrap_or_default()
    };

    for part in parts {
        cur = if cur.is_empty() && absolute {
            format!("/{part}")
        } else if cur.is_empty() {
            part.to_string()
        } else {
            posix_join(&cur, part)
        };
        if sftp.metadata(&cur).await.is_err() {
            let _ = sftp.create_dir(&cur).await;
        }
    }

    sftp.canonicalize(&expanded)
        .await
        .map_err(|e| EngineError::Ssh(format!("SFTP failed verifying directory '{expanded}': {e}")))
}

async fn read_sftp_file_bounded(
    sftp: &russh_sftp::client::SftpSession,
    remote_path: &str,
    max_bytes: usize,
) -> Result<Vec<u8>, EngineError> {
    let mut file = sftp
        .open_with_flags(remote_path, OpenFlags::READ)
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
        if buf.len().saturating_add(n) > max_bytes {
            buf.extend_from_slice(&chunk[..max_bytes.saturating_sub(buf.len())]);
            // Return one byte past the limit so caller's size classifier detects overflow cleanly.
            buf.push(0);
            break;
        }
        buf.extend_from_slice(&chunk[..n]);
    }
    Ok(buf)
}

async fn write_sftp_file_atomic(
    sftp: &russh_sftp::client::SftpSession,
    dir: &str,
    file_name: &str,
    contents: &str,
) -> Result<(), EngineError> {
    let clean_name = validate_stack_file_name(file_name)?;
    if contents.len() > MAX_STACK_TEXT_FILE_BYTES {
        return Err(EngineError::InvalidInput(format!(
            "content exceeds {} KB stack file limit",
            MAX_STACK_TEXT_FILE_BYTES / 1024
        )));
    }

    let remote_path = posix_join(dir, &clean_name);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or(0);
    let tmp_path = posix_join(dir, &format!(".podpane-tmp-{}-{nanos}", std::process::id()));
    let backup_path = posix_join(dir, &format!(".podpane-bak-{}-{nanos}", std::process::id()));

    let mut file = sftp
        .open_with_flags(
            &tmp_path,
            OpenFlags::CREATE | OpenFlags::TRUNCATE | OpenFlags::WRITE,
        )
        .await
        .map_err(|e| EngineError::Ssh(format!("SFTP failed creating temp file {tmp_path}: {e}")))?;
    if let Err(err) = file.write_all(contents.as_bytes()).await {
        let _ = sftp.remove_file(&tmp_path).await;
        return Err(EngineError::Ssh(format!(
            "SFTP failed writing {tmp_path}: {err}"
        )));
    }
    if let Err(err) = file.flush().await {
        let _ = sftp.remove_file(&tmp_path).await;
        return Err(EngineError::Ssh(format!(
            "SFTP failed flushing {tmp_path}: {err}"
        )));
    }
    drop(file);

    if sftp.rename(&tmp_path, &remote_path).await.is_ok() {
        return Ok(());
    }

    // SFTP v3 servers reject rename() onto an existing target; move target to a temporary backup
    // first and roll back if replacement fails (OxideTerm safe replace pattern).
    let had_existing = sftp.metadata(&remote_path).await.is_ok();
    if had_existing && let Err(err) = sftp.rename(&remote_path, &backup_path).await {
        let _ = sftp.remove_file(&tmp_path).await;
        return Err(EngineError::Ssh(format!(
            "SFTP failed staging backup for {remote_path}: {err}"
        )));
    }

    if let Err(err) = sftp.rename(&tmp_path, &remote_path).await {
        if had_existing {
            let _ = sftp.rename(&backup_path, &remote_path).await;
        }
        let _ = sftp.remove_file(&tmp_path).await;
        return Err(EngineError::Ssh(format!(
            "SFTP failed atomically replacing {remote_path}: {err}"
        )));
    }

    if had_existing {
        let _ = sftp.remove_file(&backup_path).await;
    }
    Ok(())
}

pub async fn browse_sftp_directory(
    session: &SshSession,
    dir_path: Option<&str>,
) -> Result<HostDirectoryListing, EngineError> {
    let sftp = session.open_sftp_channel().await?;
    let current_path = resolve_sftp_dir(&sftp, dir_path).await?;
    let entries = sftp
        .read_dir(&current_path)
        .await
        .map_err(|e| EngineError::Ssh(format!("SFTP failed listing '{current_path}': {e}")))?;

    let mut directories = Vec::new();
    let mut files = Vec::new();

    for entry in entries.take(MAX_DIR_ENTRIES) {
        let name = entry.file_name();
        if name == "." || name == ".." || validate_remote_entry_name(&name).is_err() {
            continue;
        }
        let metadata = entry.metadata();
        let full_path = posix_join(&current_path, &name);

        if metadata.is_dir() && !metadata.is_symlink() {
            if name == ".git" {
                continue;
            }
            let mut has_compose = false;
            for cand in COMPOSE_CANDIDATES {
                let candidate_path = posix_join(&full_path, cand);
                if matches!(sftp.metadata(&candidate_path).await, Ok(m) if m.is_regular()) {
                    has_compose = true;
                    break;
                }
            }
            directories.push(HostDirEntry {
                name,
                path: full_path,
                has_compose,
            });
        } else if metadata.is_regular() {
            let size_bytes = metadata.size.unwrap_or(0);
            let guardrail = classify_stack_file(&name, size_bytes, None);
            files.push(HostFileMeta {
                name,
                size_bytes,
                guardrail,
            });
        } else if metadata.is_symlink()
            && let Ok(target_meta) = sftp.metadata(&full_path).await
            && target_meta.is_regular()
        {
            let size_bytes = target_meta.size.unwrap_or(0);
            let guardrail = classify_stack_file(&name, size_bytes, None);
            files.push(HostFileMeta {
                name,
                size_bytes,
                guardrail,
            });
        }
    }

    sort_dir_entries_and_files(&mut directories, &mut files);
    let parent_path = posix_parent_path(&current_path);
    Ok(HostDirectoryListing {
        current_path,
        parent_path,
        directories,
        files,
    })
}

async fn read_sftp_git_branch(
    sftp: &russh_sftp::client::SftpSession,
    directory: &str,
) -> Option<String> {
    let head_path = posix_join(&posix_join(directory, ".git"), "HEAD");
    let bytes = read_sftp_file_bounded(sftp, &head_path, 256).await.ok()?;
    let text = String::from_utf8(bytes).ok()?;
    let trimmed = text.trim();
    if let Some(reference) = trimmed.strip_prefix("ref: refs/heads/") {
        Some(reference.trim().to_string())
    } else if trimmed.len() >= 7 {
        Some(trimmed[..7].to_string())
    } else {
        None
    }
}

pub async fn load_sftp_stack_workspace(
    session: &SshSession,
    dir_path: &str,
) -> Result<HostStackWorkspace, EngineError> {
    let sftp = session.open_sftp_channel().await?;
    let directory = resolve_sftp_dir(&sftp, Some(dir_path)).await?;
    let branch = read_sftp_git_branch(&sftp, &directory).await;
    let entries = sftp
        .read_dir(&directory)
        .await
        .map_err(|e| EngineError::Ssh(format!("SFTP failed reading '{directory}': {e}")))?;

    let mut files = Vec::new();
    for entry in entries.take(MAX_DIR_ENTRIES) {
        let name = entry.file_name();
        if name == "." || name == ".." || validate_remote_entry_name(&name).is_err() {
            continue;
        }
        let full_path = posix_join(&directory, &name);
        let wire_meta = entry.metadata();

        let size_bytes = if wire_meta.is_regular() {
            wire_meta.size.unwrap_or(0)
        } else if wire_meta.is_symlink() {
            match sftp.metadata(&full_path).await {
                Ok(target_meta) if target_meta.is_regular() => target_meta.size.unwrap_or(0),
                _ => continue,
            }
        } else {
            continue;
        };

        let pre_guard = classify_stack_file(&name, size_bytes, None);
        if !pre_guard.is_allowed() {
            files.push(HostWorkspaceFile {
                name,
                size_bytes: usize::try_from(size_bytes).unwrap_or(usize::MAX),
                content: String::new(),
                guardrail: pre_guard,
            });
            continue;
        }

        match read_sftp_file_bounded(&sftp, &full_path, MAX_STACK_TEXT_FILE_BYTES).await {
            Ok(bytes) => {
                let actual_len = bytes.len();
                let guardrail = classify_stack_file(&name, size_bytes, Some(&bytes));
                let content = if guardrail.is_allowed() {
                    String::from_utf8(bytes).unwrap_or_default()
                } else {
                    String::new()
                };
                files.push(HostWorkspaceFile {
                    name,
                    size_bytes: actual_len,
                    content,
                    guardrail,
                });
            }
            Err(_) => {
                files.push(HostWorkspaceFile {
                    name,
                    size_bytes: usize::try_from(size_bytes).unwrap_or(0),
                    content: String::new(),
                    guardrail: StackFileGuardrail::BlockedBinary,
                });
            }
        }
    }

    sort_workspace_files(&mut files);
    let name = directory
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .filter(|s| !s.is_empty())
        .unwrap_or("stack")
        .to_string();

    Ok(HostStackWorkspace {
        name,
        directory,
        branch,
        files,
    })
}

pub async fn write_sftp_stack_file(
    session: &SshSession,
    dir_path: &str,
    file_name: &str,
    content: &str,
) -> Result<(), EngineError> {
    let sftp = session.open_sftp_channel().await?;
    let resolved_dir = ensure_sftp_dir_all(&sftp, dir_path).await?;
    write_sftp_file_atomic(&sftp, &resolved_dir, file_name, content).await
}

pub async fn mkdir_sftp(
    session: &SshSession,
    parent_dir: &str,
    folder_name: &str,
) -> Result<String, EngineError> {
    validate_remote_entry_name(folder_name.trim())?;
    let sftp = session.open_sftp_channel().await?;
    let parent = resolve_sftp_dir(&sftp, Some(parent_dir)).await?;
    let full = posix_join(&parent, folder_name.trim());
    ensure_sftp_dir_all(&sftp, &full).await
}

pub async fn create_sftp_stack_directory(
    session: &SshSession,
    dir_path: &str,
    files: &[(String, String)],
) -> Result<HostStackWorkspace, EngineError> {
    let sftp = session.open_sftp_channel().await?;
    let resolved_dir = ensure_sftp_dir_all(&sftp, dir_path).await?;
    for (fname, content) in files {
        write_sftp_file_atomic(&sftp, &resolved_dir, fname, content).await?;
    }
    load_sftp_stack_workspace(session, &resolved_dir).await
}

pub async fn read_remote_stack_file(
    session: &SshSession,
    root: &str,
    relative: &str,
) -> Result<String, EngineError> {
    let remote_path = validate_stack_file_path(root, relative)?;
    let sftp = session.open_sftp_channel().await?;
    let buf = read_sftp_file_bounded(&sftp, &remote_path, MAX_STACK_TEXT_FILE_BYTES).await?;
    if buf.len() > MAX_STACK_TEXT_FILE_BYTES {
        return Err(EngineError::InvalidInput(format!(
            "remote file '{remote_path}' exceeds {} KB editor limit",
            MAX_STACK_TEXT_FILE_BYTES / 1024
        )));
    }
    if buf.contains(&0) {
        return Err(EngineError::InvalidInput(format!(
            "'{remote_path}' contains binary bytes"
        )));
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
    let remote_path = validate_stack_file_path(root, relative)?;
    let (dir, fname) = remote_path
        .rsplit_once('/')
        .ok_or_else(|| EngineError::InvalidInput(format!("invalid remote path '{remote_path}'")))?;
    let dir_str = if dir.is_empty() { "/" } else { dir };
    let sftp = session.open_sftp_channel().await?;
    write_sftp_file_atomic(&sftp, dir_str, fname, contents).await
}
