use std::io::Read as _;
use std::path::{Path, PathBuf};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64_STANDARD;
use podpane_core::safety::{EngineOperation, WriteLockGuard};
use podpane_platform::ssh::shell_escape;

use crate::error::EngineError;

/// Maximum text file size (256 KB) permitted for reading or editing in Deploy Compose workspaces.
pub const MAX_STACK_TEXT_FILE_BYTES: usize = 256 * 1024;
/// Maximum directory entries returned per directory browse or workspace scan.
pub const MAX_DIR_ENTRIES: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StackFileGuardrail {
    Allowed,
    BlockedExtension,
    BlockedTooLarge { size_bytes: u64, max_bytes: usize },
    BlockedBinary,
}

impl StackFileGuardrail {
    pub fn is_allowed(self) -> bool {
        matches!(self, Self::Allowed)
    }

    pub fn badge_label(self) -> Option<&'static str> {
        match self {
            Self::Allowed => None,
            Self::BlockedExtension => Some("unsupported"),
            Self::BlockedTooLarge { .. } => Some(">256 KB"),
            Self::BlockedBinary => Some("binary"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostDirEntry {
    pub name: String,
    pub path: String,
    pub has_compose: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostFileMeta {
    pub name: String,
    pub size_bytes: u64,
    pub guardrail: StackFileGuardrail,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostDirectoryListing {
    pub current_path: String,
    pub parent_path: Option<String>,
    pub directories: Vec<HostDirEntry>,
    pub files: Vec<HostFileMeta>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostWorkspaceFile {
    pub name: String,
    pub size_bytes: usize,
    pub content: String,
    pub guardrail: StackFileGuardrail,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostStackWorkspace {
    pub name: String,
    pub directory: String,
    pub branch: Option<String>,
    pub files: Vec<HostWorkspaceFile>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LinuxHostMetricsSample {
    pub cpu_1: Option<(u64, u64)>,
    pub cpu_2: Option<(u64, u64)>,
    pub mem_total_bytes: u64,
    pub mem_used_bytes: u64,
    pub net_rx_bytes: u64,
    pub net_tx_bytes: u64,
    pub disk_total_bytes: u64,
    pub disk_used_bytes: u64,
    pub disk_avail_bytes: u64,
}

/// Checks whether a filename is permitted by Podpane's small-text-only Compose workspace guardrail.
///
/// Explicitly blocks private key/certificate files, databases, archives, images, and compiled
/// binaries, while allowing Compose YAML, `.env` variants, Markdown/text docs, and plain config files.
pub fn is_allowed_stack_text_file(file_name: &str) -> bool {
    let trimmed = file_name.trim();
    if trimmed.is_empty()
        || trimmed == "."
        || trimmed == ".."
        || trimmed.contains('/')
        || trimmed.contains('\\')
        || trimmed.contains('\0')
    {
        return false;
    }

    let lower = trimmed.to_ascii_lowercase();

    // Hard deny private keys, keystores, databases, archives, and binary blobs.
    const DENIED_EXACT: &[&str] = &[
        "id_rsa",
        "id_ed25519",
        "id_ecdsa",
        "id_dsa",
        "authorized_keys",
        "known_hosts",
    ];
    if DENIED_EXACT.contains(&lower.as_str()) {
        return false;
    }

    const DENIED_EXTENSIONS: &[&str] = &[
        ".pem", ".key", ".p12", ".pfx", ".kdbx", ".jks", ".der", ".crt", ".cer", ".sqlite",
        ".sqlite3", ".db", ".db-wal", ".db-shm", ".wal", ".shm", ".tar", ".gz", ".tgz", ".bz2",
        ".xz", ".zst", ".zip", ".7z", ".rar", ".exe", ".dll", ".so", ".dylib", ".bin", ".o", ".a",
        ".wasm", ".pyc", ".class", ".jar", ".png", ".jpg", ".jpeg", ".gif", ".webp", ".ico",
        ".bmp", ".pdf", ".mp4", ".mp3", ".wav", ".iso", ".img", ".qcow2", ".vhdx", ".vmdk",
    ];
    if DENIED_EXTENSIONS.iter().any(|ext| lower.ends_with(ext)) {
        return false;
    }

    // Exact / prefix allowlist for common extensionless or dotfile stack configs.
    if lower == ".env"
        || lower.starts_with(".env.")
        || lower == "dockerfile"
        || lower.starts_with("dockerfile.")
        || lower == "containerfile"
        || lower.starts_with("containerfile.")
        || lower == "caddyfile"
        || lower == "makefile"
        || lower == "procfile"
        || lower == "readme"
        || lower == "license"
        || lower == ".dockerignore"
        || lower == ".containerignore"
        || lower == ".gitignore"
    {
        return true;
    }

    const ALLOWED_EXTENSIONS: &[&str] = &[
        ".yml",
        ".yaml",
        ".env",
        ".md",
        ".markdown",
        ".txt",
        ".conf",
        ".cfg",
        ".ini",
        ".toml",
        ".json",
        ".jsonc",
        ".properties",
        ".sh",
        ".sql",
        ".xml",
        ".html",
        ".css",
        ".container",
        ".pod",
        ".volume",
        ".network",
        ".kube",
        ".service",
        ".socket",
        ".timer",
        ".example",
        ".sample",
        ".template",
    ];
    ALLOWED_EXTENSIONS.iter().any(|ext| lower.ends_with(ext))
}

pub fn classify_stack_file(
    file_name: &str,
    size_bytes: u64,
    content_bytes: Option<&[u8]>,
) -> StackFileGuardrail {
    if !is_allowed_stack_text_file(file_name) {
        return StackFileGuardrail::BlockedExtension;
    }
    if size_bytes > MAX_STACK_TEXT_FILE_BYTES as u64 {
        return StackFileGuardrail::BlockedTooLarge {
            size_bytes,
            max_bytes: MAX_STACK_TEXT_FILE_BYTES,
        };
    }
    if let Some(bytes) = content_bytes {
        if bytes.len() > MAX_STACK_TEXT_FILE_BYTES {
            return StackFileGuardrail::BlockedTooLarge {
                size_bytes: bytes.len() as u64,
                max_bytes: MAX_STACK_TEXT_FILE_BYTES,
            };
        }
        if bytes.contains(&0) || std::str::from_utf8(bytes).is_err() {
            return StackFileGuardrail::BlockedBinary;
        }
    }
    StackFileGuardrail::Allowed
}

pub fn validate_host_dir_path(path: &str) -> Result<String, EngineError> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Err(EngineError::InvalidInput(
            "directory path cannot be empty".to_string(),
        ));
    }
    if trimmed.chars().any(|c| c.is_control()) {
        return Err(EngineError::InvalidInput(
            "directory path contains control characters".to_string(),
        ));
    }
    Ok(trimmed.to_string())
}

pub fn validate_stack_file_name(file_name: &str) -> Result<String, EngineError> {
    let trimmed = file_name.trim();
    validate_remote_entry_name(trimmed)
        .map_err(|_| EngineError::InvalidInput(format!("invalid stack file name: {file_name}")))?;
    if !is_allowed_stack_text_file(trimmed) {
        return Err(EngineError::InvalidInput(format!(
            "file '{trimmed}' is blocked by guardrail (only small text/config files like .yml, .env, .md, .txt, .conf are permitted)"
        )));
    }
    Ok(trimmed.to_string())
}

/// Validates that a remote or host directory entry name is a single safe path component.
pub fn validate_remote_entry_name(name: &str) -> Result<(), EngineError> {
    let trimmed = name.trim();
    if trimmed.is_empty()
        || trimmed == "."
        || trimmed == ".."
        || name
            .chars()
            .any(|c| matches!(c, '/' | '\\' | '\r' | '\n' | '\0') || c.is_control())
    {
        return Err(EngineError::InvalidInput(format!(
            "unsafe directory entry name: {name}"
        )));
    }
    Ok(())
}

pub fn posix_parent_path(path: &str) -> Option<String> {
    let clean = path.trim_end_matches('/');
    if clean.is_empty() || clean == "/" {
        return None;
    }
    match clean.rfind('/') {
        Some(0) => Some("/".to_string()),
        Some(idx) => Some(clean[..idx].to_string()),
        None => None,
    }
}

pub fn posix_join(base: &str, segment: &str) -> String {
    if base == "/" {
        format!("/{}", segment.trim_start_matches('/'))
    } else {
        format!(
            "{}/{}",
            base.trim_end_matches('/'),
            segment.trim_start_matches('/')
        )
    }
}

fn posix_target_expr(dir_path: Option<&str>) -> Result<String, EngineError> {
    match dir_path.map(str::trim).filter(|s| !s.is_empty()) {
        None | Some("~") => Ok("\"$HOME\"".to_string()),
        Some(p) if p.starts_with("~/") => {
            let rest = validate_host_dir_path(&p[2..])?;
            Ok(format!("\"$HOME\"/{}", shell_escape(&rest)))
        }
        Some(p) => {
            let valid = validate_host_dir_path(p)?;
            Ok(shell_escape(&valid))
        }
    }
}

pub fn build_browse_dir_script(dir_path: Option<&str>) -> Result<String, EngineError> {
    let target = posix_target_expr(dir_path)?;
    Ok(format!(
        "LC_ALL=C\n\
         target={target}\n\
         cd -- \"$target\" 2>/dev/null || {{ echo \"ERR:Cannot open directory\"; exit 2; }}\n\
         pwd_val=$(pwd)\n\
         printf 'PWD\\t%s\\n' \"$pwd_val\"\n\
         count=0\n\
         for entry in * .[!.]* ..?*; do\n\
           [ -e \"$entry\" ] || continue\n\
           count=$((count + 1))\n\
           [ \"$count\" -le {MAX_DIR_ENTRIES} ] || break\n\
           if [ -d \"$entry\" ] && [ ! -L \"$entry\" ]; then\n\
             has_c=0\n\
             if [ -f \"$entry/compose.yml\" ] || [ -f \"$entry/compose.yaml\" ] || [ -f \"$entry/docker-compose.yml\" ] || [ -f \"$entry/docker-compose.yaml\" ]; then\n\
               has_c=1\n\
             fi\n\
             printf 'D\\t%s\\t%s\\n' \"$entry\" \"$has_c\"\n\
           elif [ -f \"$entry\" ] && [ ! -d \"$entry\" ] && [ ! -p \"$entry\" ]; then\n\
             sz=$(wc -c < \"$entry\" 2>/dev/null | tr -d ' ') || sz=0\n\
             printf 'F\\t%s\\t%s\\n' \"$entry\" \"${{sz:-0}}\"\n\
           fi\n\
         done\n"
    ))
}

pub fn parse_browse_dir_output(raw: &str) -> Result<HostDirectoryListing, EngineError> {
    let mut current_path = String::new();
    let mut directories = Vec::new();
    let mut files = Vec::new();

    for line in raw.lines() {
        let trimmed = line.trim_end_matches('\r');
        if let Some(err_msg) = trimmed.strip_prefix("ERR:") {
            return Err(EngineError::InvalidInput(err_msg.trim().to_string()));
        }
        if let Some(pwd) = trimmed.strip_prefix("PWD\t") {
            current_path = pwd.trim().to_string();
        } else if let Some(rest) = trimmed.strip_prefix("D\t") {
            let mut parts = rest.splitn(2, '\t');
            let name = parts.next().unwrap_or("").trim();
            let has_c = parts.next().unwrap_or("0").trim() == "1";
            if !name.is_empty() && name != ".git" {
                let full = posix_join(&current_path, name);
                directories.push(HostDirEntry {
                    name: name.to_string(),
                    path: full,
                    has_compose: has_c,
                });
            }
        } else if let Some(rest) = trimmed.strip_prefix("F\t") {
            let mut parts = rest.splitn(2, '\t');
            let name = parts.next().unwrap_or("").trim();
            let size_bytes = parts
                .next()
                .unwrap_or("0")
                .trim()
                .parse::<u64>()
                .unwrap_or(0);
            if !name.is_empty() {
                let guardrail = classify_stack_file(name, size_bytes, None);
                files.push(HostFileMeta {
                    name: name.to_string(),
                    size_bytes,
                    guardrail,
                });
            }
        }
    }

    if current_path.is_empty() {
        return Err(EngineError::Transport(
            "host directory listing returned empty path".to_string(),
        ));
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

pub fn build_load_workspace_script(dir_path: &str) -> Result<String, EngineError> {
    let target = posix_target_expr(Some(dir_path))?;
    let max_bytes = MAX_STACK_TEXT_FILE_BYTES;
    let cap_plus_one = MAX_STACK_TEXT_FILE_BYTES + 1;
    Ok(format!(
        "LC_ALL=C\n\
         target={target}\n\
         cd -- \"$target\" 2>/dev/null || {{ echo \"ERR:Directory not found: {dir_path}\"; exit 2; }}\n\
         pwd_val=$(pwd)\n\
         printf 'PWD\\t%s\\n' \"$pwd_val\"\n\
         if [ -d .git ]; then\n\
           br=$(git rev-parse --abbrev-ref HEAD 2>/dev/null || true)\n\
           [ -n \"$br\" ] && printf 'BRANCH\\t%s\\n' \"$br\"\n\
         fi\n\
         count=0\n\
         for entry in * .[!.]* ..?*; do\n\
           [ -e \"$entry\" ] && [ -f \"$entry\" ] && [ ! -d \"$entry\" ] && [ ! -p \"$entry\" ] || continue\n\
           count=$((count + 1))\n\
           [ \"$count\" -le {MAX_DIR_ENTRIES} ] || break\n\
           sz=$(wc -c < \"$entry\" 2>/dev/null | tr -d ' ') || sz=0\n\
           sz=${{sz:-0}}\n\
           if [ \"$sz\" -le {max_bytes} ]; then\n\
             b64=$(head -c {cap_plus_one} -- \"$entry\" 2>/dev/null | base64 | tr -d '\\r\\n')\n\
             printf 'B64\\t%s\\t%s\\t%s\\n' \"$entry\" \"$sz\" \"$b64\"\n\
           else\n\
             printf 'META\\t%s\\t%s\\n' \"$entry\" \"$sz\"\n\
           fi\n\
         done\n"
    ))
}

pub fn parse_load_workspace_output(raw: &str) -> Result<HostStackWorkspace, EngineError> {
    let mut directory = String::new();
    let mut branch = None;
    let mut files = Vec::new();

    for line in raw.lines() {
        let trimmed = line.trim_end_matches('\r');
        if let Some(err_msg) = trimmed.strip_prefix("ERR:") {
            return Err(EngineError::InvalidInput(err_msg.trim().to_string()));
        }
        if let Some(pwd) = trimmed.strip_prefix("PWD\t") {
            directory = pwd.trim().to_string();
        } else if let Some(br) = trimmed.strip_prefix("BRANCH\t") {
            let b = br.trim();
            if !b.is_empty() {
                branch = Some(b.to_string());
            }
        } else if let Some(rest) = trimmed.strip_prefix("META\t") {
            let mut parts = rest.splitn(2, '\t');
            let name = parts.next().unwrap_or("").trim();
            let sz = parts
                .next()
                .unwrap_or("0")
                .trim()
                .parse::<u64>()
                .unwrap_or(0);
            if !name.is_empty() {
                let guardrail = classify_stack_file(name, sz, None);
                files.push(HostWorkspaceFile {
                    name: name.to_string(),
                    size_bytes: usize::try_from(sz).unwrap_or(usize::MAX),
                    content: String::new(),
                    guardrail,
                });
            }
        } else if let Some(rest) = trimmed.strip_prefix("B64\t") {
            let mut parts = rest.splitn(3, '\t');
            let name = parts.next().unwrap_or("").trim();
            let sz = parts
                .next()
                .unwrap_or("0")
                .trim()
                .parse::<u64>()
                .unwrap_or(0);
            let b64 = parts.next().unwrap_or("").trim();
            if name.is_empty() {
                continue;
            }
            if !is_allowed_stack_text_file(name) {
                files.push(HostWorkspaceFile {
                    name: name.to_string(),
                    size_bytes: usize::try_from(sz).unwrap_or(usize::MAX),
                    content: String::new(),
                    guardrail: StackFileGuardrail::BlockedExtension,
                });
                continue;
            }
            match BASE64_STANDARD.decode(b64) {
                Ok(decoded) => {
                    let guardrail = classify_stack_file(name, sz, Some(&decoded));
                    let content = if guardrail.is_allowed() {
                        String::from_utf8(decoded).unwrap_or_default()
                    } else {
                        String::new()
                    };
                    files.push(HostWorkspaceFile {
                        name: name.to_string(),
                        size_bytes: usize::try_from(sz).unwrap_or(content.len()),
                        content,
                        guardrail,
                    });
                }
                Err(_) => {
                    files.push(HostWorkspaceFile {
                        name: name.to_string(),
                        size_bytes: usize::try_from(sz).unwrap_or(0),
                        content: String::new(),
                        guardrail: StackFileGuardrail::BlockedBinary,
                    });
                }
            }
        }
    }

    if directory.is_empty() {
        return Err(EngineError::Transport(
            "failed to resolve stack workspace directory".to_string(),
        ));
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

pub fn sort_dir_entries_and_files(directories: &mut [HostDirEntry], files: &mut [HostFileMeta]) {
    directories.sort_by(|a, b| {
        b.has_compose
            .cmp(&a.has_compose)
            .then_with(|| a.name.starts_with('.').cmp(&b.name.starts_with('.')))
            .then_with(|| {
                a.name
                    .to_ascii_lowercase()
                    .cmp(&b.name.to_ascii_lowercase())
            })
    });
    files.sort_by(|a, b| {
        b.guardrail
            .is_allowed()
            .cmp(&a.guardrail.is_allowed())
            .then_with(|| {
                a.name
                    .to_ascii_lowercase()
                    .cmp(&b.name.to_ascii_lowercase())
            })
    });
}

pub fn sort_workspace_files(files: &mut [HostWorkspaceFile]) {
    let priority = |name: &str| -> u8 {
        let lower = name.to_ascii_lowercase();
        if matches!(
            lower.as_str(),
            "compose.yml" | "compose.yaml" | "docker-compose.yml" | "docker-compose.yaml"
        ) {
            0
        } else if lower == ".env" || lower.starts_with(".env.") {
            1
        } else if lower.starts_with("readme") {
            2
        } else {
            3
        }
    };
    files.sort_by(|a, b| {
        b.guardrail
            .is_allowed()
            .cmp(&a.guardrail.is_allowed())
            .then_with(|| priority(&a.name).cmp(&priority(&b.name)))
            .then_with(|| {
                a.name
                    .to_ascii_lowercase()
                    .cmp(&b.name.to_ascii_lowercase())
            })
    });
}

pub fn build_write_file_script(
    guard: WriteLockGuard,
    host_alias: &str,
    dir_path: &str,
    file_name: &str,
    content: &str,
) -> Result<String, EngineError> {
    guard
        .authorize(host_alias, EngineOperation::SaveRemoteFile)
        .map_err(|_| EngineError::WriteLocked {
            host_alias: host_alias.to_string(),
            operation: EngineOperation::SaveRemoteFile.label(),
        })?;
    let clean_name = validate_stack_file_name(file_name)?;
    if content.len() > MAX_STACK_TEXT_FILE_BYTES {
        return Err(EngineError::InvalidInput(format!(
            "file '{clean_name}' exceeds {} KB limit",
            MAX_STACK_TEXT_FILE_BYTES / 1024
        )));
    }
    let target = posix_target_expr(Some(dir_path))?;
    let escaped_name = shell_escape(&clean_name);
    let b64 = BASE64_STANDARD.encode(content.as_bytes());
    Ok(format!(
        "set -e\n\
         target={target}\n\
         mkdir -p -- \"$target\"\n\
         cd -- \"$target\"\n\
         tmp=\".podpane-tmp-$$\"\n\
         printf '%s' '{b64}' | base64 -d > \"$tmp\"\n\
         mv -f -- \"$tmp\" {escaped_name}\n"
    ))
}

pub fn build_create_stack_script(
    guard: WriteLockGuard,
    host_alias: &str,
    dir_path: &str,
    files: &[(String, String)],
) -> Result<String, EngineError> {
    guard
        .authorize(host_alias, EngineOperation::SaveRemoteFile)
        .map_err(|_| EngineError::WriteLocked {
            host_alias: host_alias.to_string(),
            operation: EngineOperation::SaveRemoteFile.label(),
        })?;
    let target = posix_target_expr(Some(dir_path))?;
    let mut script = format!(
        "set -e\n\
         target={target}\n\
         mkdir -p -- \"$target\"\n\
         cd -- \"$target\"\n"
    );
    for (idx, (fname, content)) in files.iter().enumerate() {
        let clean_name = validate_stack_file_name(fname)?;
        if content.len() > MAX_STACK_TEXT_FILE_BYTES {
            return Err(EngineError::InvalidInput(format!(
                "file '{clean_name}' exceeds {} KB limit",
                MAX_STACK_TEXT_FILE_BYTES / 1024
            )));
        }
        let escaped_name = shell_escape(&clean_name);
        let b64 = BASE64_STANDARD.encode(content.as_bytes());
        script.push_str(&format!(
            "tmp=\".podpane-init-{idx}-$$\"\n\
             printf '%s' '{b64}' | base64 -d > \"$tmp\"\n\
             mv -f -- \"$tmp\" {escaped_name}\n"
        ));
    }
    Ok(script)
}

pub fn browse_local_directory(dir_path: Option<&str>) -> Result<HostDirectoryListing, EngineError> {
    let resolved = resolve_local_dir(dir_path)?;
    let entries = std::fs::read_dir(&resolved).map_err(|e| {
        EngineError::Transport(format!(
            "failed to read directory {}: {e}",
            resolved.display()
        ))
    })?;

    let mut directories = Vec::new();
    let mut files = Vec::new();

    for entry in entries.flatten().take(MAX_DIR_ENTRIES) {
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        let Some(name) = entry.file_name().to_str().map(str::to_string) else {
            continue;
        };
        let path = entry.path();
        if file_type.is_dir() && !file_type.is_symlink() && name != ".git" {
            let has_compose = [
                "compose.yml",
                "compose.yaml",
                "docker-compose.yml",
                "docker-compose.yaml",
            ]
            .iter()
            .any(|c| path.join(c).is_file());
            directories.push(HostDirEntry {
                name,
                path: path.display().to_string(),
                has_compose,
            });
        } else if file_type.is_file() || (file_type.is_symlink() && path.is_file()) {
            let size_bytes = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
            let guardrail = classify_stack_file(&name, size_bytes, None);
            files.push(HostFileMeta {
                name,
                size_bytes,
                guardrail,
            });
        }
    }

    sort_dir_entries_and_files(&mut directories, &mut files);

    let parent_path = resolved.parent().map(|p| p.display().to_string());
    Ok(HostDirectoryListing {
        current_path: resolved.display().to_string(),
        parent_path,
        directories,
        files,
    })
}

pub fn load_local_stack_workspace(dir_path: &str) -> Result<HostStackWorkspace, EngineError> {
    let resolved = resolve_local_dir(Some(dir_path))?;
    let entries = std::fs::read_dir(&resolved).map_err(|e| {
        EngineError::Transport(format!(
            "failed to read workspace {}: {e}",
            resolved.display()
        ))
    })?;

    let mut files = Vec::new();
    for entry in entries.flatten().take(MAX_DIR_ENTRIES) {
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        let path = entry.path();
        let is_regular = ft.is_file() || (ft.is_symlink() && path.is_file());
        if !is_regular {
            continue;
        }
        let Some(name) = entry.file_name().to_str().map(str::to_string) else {
            continue;
        };
        let size_bytes = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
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

        let path = entry.path();
        match read_bounded_regular_file(&path) {
            Ok(bytes) => {
                let guardrail = classify_stack_file(&name, size_bytes, Some(&bytes));
                let actual_len = bytes.len();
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
    let branch = read_local_git_branch(&resolved);
    let name = resolved
        .file_name()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("local-stack")
        .to_string();

    Ok(HostStackWorkspace {
        name,
        directory: resolved.display().to_string(),
        branch,
        files,
    })
}

pub fn write_local_stack_file(
    guard: WriteLockGuard,
    host_alias: &str,
    dir_path: &str,
    file_name: &str,
    content: &str,
) -> Result<(), EngineError> {
    guard
        .authorize(host_alias, EngineOperation::SaveRemoteFile)
        .map_err(|_| EngineError::WriteLocked {
            host_alias: host_alias.to_string(),
            operation: EngineOperation::SaveRemoteFile.label(),
        })?;
    let clean_name = validate_stack_file_name(file_name)?;
    if content.len() > MAX_STACK_TEXT_FILE_BYTES {
        return Err(EngineError::InvalidInput(format!(
            "file '{clean_name}' exceeds {} KB limit",
            MAX_STACK_TEXT_FILE_BYTES / 1024
        )));
    }
    let dir = resolve_local_dir(Some(dir_path))?;
    std::fs::create_dir_all(&dir).map_err(|e| {
        EngineError::Transport(format!("failed to create directory {}: {e}", dir.display()))
    })?;
    let dest = dir.join(&clean_name);
    let tmp = dir.join(format!(".podpane-tmp-{}", std::process::id()));
    std::fs::write(&tmp, content.as_bytes())
        .map_err(|e| EngineError::Transport(format!("failed writing temp file: {e}")))?;
    std::fs::rename(&tmp, &dest).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        EngineError::Transport(format!("failed saving {}: {e}", dest.display()))
    })?;
    Ok(())
}

pub fn create_local_stack_directory(
    guard: WriteLockGuard,
    host_alias: &str,
    dir_path: &str,
    files: &[(String, String)],
) -> Result<HostStackWorkspace, EngineError> {
    guard
        .authorize(host_alias, EngineOperation::SaveRemoteFile)
        .map_err(|_| EngineError::WriteLocked {
            host_alias: host_alias.to_string(),
            operation: EngineOperation::SaveRemoteFile.label(),
        })?;
    let dir = resolve_local_dir_allow_missing(dir_path)?;
    std::fs::create_dir_all(&dir).map_err(|e| {
        EngineError::Transport(format!("failed to create directory {}: {e}", dir.display()))
    })?;
    let dir_str = dir.display().to_string();
    for (fname, content) in files {
        write_local_stack_file(guard, host_alias, &dir_str, fname, content)?;
    }
    load_local_stack_workspace(&dir_str)
}

/// Scans a local OS folder and returns only small guardrail-approved text files (<= 256 KB)
/// ready to be synced/uploaded to a WSL2 or Remote SSH host stack workspace.
pub fn collect_importable_local_stack_files(
    local_dir: &Path,
) -> Result<Vec<(String, String)>, EngineError> {
    let entries = std::fs::read_dir(local_dir).map_err(|e| {
        EngineError::Transport(format!(
            "failed to read local folder {}: {e}",
            local_dir.display()
        ))
    })?;
    let mut out = Vec::new();
    for entry in entries.flatten().take(MAX_DIR_ENTRIES) {
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        let path = entry.path();
        if !(ft.is_file() || (ft.is_symlink() && path.is_file())) {
            continue;
        }
        let Some(name) = entry.file_name().to_str().map(str::to_string) else {
            continue;
        };
        let size_bytes = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        if !classify_stack_file(&name, size_bytes, None).is_allowed() {
            continue;
        }
        if let Ok(bytes) = read_bounded_regular_file(&entry.path())
            && classify_stack_file(&name, size_bytes, Some(&bytes)).is_allowed()
            && let Ok(text) = String::from_utf8(bytes)
        {
            out.push((name, text));
        }
    }
    Ok(out)
}

fn read_bounded_regular_file(path: &Path) -> Result<Vec<u8>, std::io::Error> {
    let file = std::fs::File::open(path)?;
    let cap = (MAX_STACK_TEXT_FILE_BYTES + 1) as u64;
    let mut buf = Vec::new();
    file.take(cap).read_to_end(&mut buf)?;
    Ok(buf)
}

fn read_local_git_branch(dir: &Path) -> Option<String> {
    let head = std::fs::read_to_string(dir.join(".git").join("HEAD")).ok()?;
    let trimmed = head.trim();
    if let Some(reference) = trimmed.strip_prefix("ref: refs/heads/") {
        Some(reference.trim().to_string())
    } else if trimmed.len() >= 7 {
        Some(trimmed[..7].to_string())
    } else {
        None
    }
}

fn resolve_local_dir(dir_path: Option<&str>) -> Result<PathBuf, EngineError> {
    let raw = match dir_path.map(str::trim).filter(|s| !s.is_empty()) {
        None | Some("~") => podpane_platform::ssh::expand_tilde_path("~"),
        Some(p) => podpane_platform::ssh::expand_tilde_path(p),
    };
    std::fs::canonicalize(&raw).or(Ok(raw))
}

fn resolve_local_dir_allow_missing(dir_path: &str) -> Result<PathBuf, EngineError> {
    let valid = validate_host_dir_path(dir_path)?;
    Ok(podpane_platform::ssh::expand_tilde_path(&valid))
}

pub fn build_linux_host_metrics_script(two_cpu_ticks: bool) -> &'static str {
    if two_cpu_ticks {
        "LC_ALL=C\n\
         printf 'CPU1 '; head -n 1 /proc/stat 2>/dev/null || echo ''\n\
         sleep 0.08 2>/dev/null || true\n\
         printf 'CPU2 '; head -n 1 /proc/stat 2>/dev/null || echo ''\n\
         echo '===MEM==='\n\
         head -n 8 /proc/meminfo 2>/dev/null || true\n\
         echo '===NET==='\n\
         cat /proc/net/dev 2>/dev/null || true\n\
         echo '===DF==='\n\
         df -B1 -P \"$HOME\" / 2>/dev/null || true\n"
    } else {
        "LC_ALL=C\n\
         printf 'CPU1 '; head -n 1 /proc/stat 2>/dev/null || echo ''\n\
         echo '===MEM==='\n\
         head -n 8 /proc/meminfo 2>/dev/null || true\n\
         echo '===NET==='\n\
         cat /proc/net/dev 2>/dev/null || true\n\
         echo '===DF==='\n\
         df -B1 -P \"$HOME\" / 2>/dev/null || true\n"
    }
}

pub fn parse_linux_host_metrics_output(raw: &str) -> LinuxHostMetricsSample {
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Section {
        Header,
        Mem,
        Net,
        Df,
    }

    let mut sample = LinuxHostMetricsSample::default();
    let mut section = Section::Header;
    let mut mem_total_kb = 0_u64;
    let mut mem_avail_kb: Option<u64> = None;
    let mut mem_free_kb = 0_u64;
    let mut mem_buffers_kb = 0_u64;
    let mut mem_cached_kb = 0_u64;

    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        match trimmed {
            "===MEM===" => {
                section = Section::Mem;
                continue;
            }
            "===NET===" => {
                section = Section::Net;
                continue;
            }
            "===DF===" => {
                section = Section::Df;
                continue;
            }
            _ => {}
        }

        match section {
            Section::Header => {
                if let Some(rest) = trimmed.strip_prefix("CPU1 ") {
                    sample.cpu_1 = parse_proc_stat_cpu_line(rest);
                } else if let Some(rest) = trimmed.strip_prefix("CPU2 ") {
                    sample.cpu_2 = parse_proc_stat_cpu_line(rest);
                }
            }
            Section::Mem => {
                if let Some((key, val_part)) = trimmed.split_once(':') {
                    let kb = val_part
                        .split_whitespace()
                        .next()
                        .and_then(|n| n.parse::<u64>().ok())
                        .unwrap_or(0);
                    match key.trim() {
                        "MemTotal" => mem_total_kb = kb,
                        "MemAvailable" => mem_avail_kb = Some(kb),
                        "MemFree" => mem_free_kb = kb,
                        "Buffers" => mem_buffers_kb = kb,
                        "Cached" => mem_cached_kb = kb,
                        _ => {}
                    }
                }
            }
            Section::Net => {
                if let Some((iface, stats)) = trimmed.split_once(':') {
                    let iface_name = iface.trim();
                    // Sum physical/virtual VM uplink interfaces (skip loopback and per-container veth duplicates).
                    if iface_name == "lo"
                        || iface_name.starts_with("veth")
                        || iface_name.starts_with("cni")
                        || iface_name.starts_with("podman")
                        || iface_name.starts_with("docker")
                        || iface_name.starts_with("br-")
                    {
                        continue;
                    }
                    let cols: Vec<&str> = stats.split_whitespace().collect();
                    if cols.len() >= 9 {
                        let rx = cols[0].parse::<u64>().unwrap_or(0);
                        let tx = cols[8].parse::<u64>().unwrap_or(0);
                        sample.net_rx_bytes = sample.net_rx_bytes.saturating_add(rx);
                        sample.net_tx_bytes = sample.net_tx_bytes.saturating_add(tx);
                    }
                }
            }
            Section::Df => {
                if trimmed.starts_with("Filesystem") || sample.disk_total_bytes > 0 {
                    continue;
                }
                let cols: Vec<&str> = trimmed.split_whitespace().collect();
                if cols.len() >= 6
                    && let (Ok(total), Ok(used), Ok(avail)) = (
                        cols[1].parse::<u64>(),
                        cols[2].parse::<u64>(),
                        cols[3].parse::<u64>(),
                    )
                    && total > 0
                {
                    sample.disk_total_bytes = total;
                    sample.disk_used_bytes = used;
                    sample.disk_avail_bytes = avail;
                }
            }
        }
    }

    if mem_total_kb > 0 {
        sample.mem_total_bytes = mem_total_kb.saturating_mul(1024);
        let avail_kb = mem_avail_kb.unwrap_or_else(|| {
            mem_free_kb
                .saturating_add(mem_buffers_kb)
                .saturating_add(mem_cached_kb)
        });
        sample.mem_used_bytes = mem_total_kb.saturating_sub(avail_kb).saturating_mul(1024);
    }

    sample
}

pub fn parse_proc_stat_cpu_line(line: &str) -> Option<(u64, u64)> {
    let mut parts = line.split_whitespace();
    let tag = parts.next()?;
    if tag != "cpu" {
        return None;
    }
    let vals: Vec<u64> = parts.filter_map(|s| s.parse::<u64>().ok()).collect();
    if vals.len() < 4 {
        return None;
    }
    let total: u64 = vals.iter().sum();
    let idle = vals[3].saturating_add(vals.get(4).copied().unwrap_or(0));
    let busy = total.saturating_sub(idle);
    Some((busy, total))
}

pub fn cpu_percent_from_ticks(prev: (u64, u64), curr: (u64, u64)) -> Option<f64> {
    let busy_delta = curr.0.checked_sub(prev.0)?;
    let total_delta = curr.1.checked_sub(prev.1)?;
    if total_delta == 0 {
        return None;
    }
    Some(((busy_delta as f64 / total_delta as f64) * 100.0).clamp(0.0, 100.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remote_entry_name_rejects_traversal_and_control_bytes() {
        assert!(validate_remote_entry_name("compose.yml").is_ok());
        assert!(validate_remote_entry_name(".env.production").is_ok());
        for bad in [
            "",
            "   ",
            ".",
            "..",
            "../secret",
            "a/b",
            "a\\b",
            "foo\0bar",
            "line\nbreak",
            "cr\rtest",
        ] {
            assert!(
                validate_remote_entry_name(bad).is_err(),
                "expected '{bad}' to be rejected"
            );
        }
    }

    #[test]
    fn workspace_script_allows_symlinked_regular_files() {
        let script = build_load_workspace_script("/srv/stacks/web").unwrap();
        assert!(!script.contains("[ ! -L"));
        assert!(script.contains("[ -f \"$entry\" ]"));
    }
}
