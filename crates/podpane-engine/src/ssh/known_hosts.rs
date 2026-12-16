use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use base64::Engine as _;
use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD};
use hmac::{Hmac, Mac};
use sha1::Sha1;
use sha2::{Digest, Sha256};

use crate::error::EngineError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostKeyStatus {
    Trusted,
    Unknown {
        host: String,
        port: u16,
        algorithm: String,
        fingerprint: String,
        key_blob_base64: String,
    },
    Mismatch {
        host: String,
        port: u16,
        expected_fingerprint: String,
        actual_fingerprint: String,
        line: usize,
    },
}

pub fn default_known_hosts_path() -> Option<PathBuf> {
    podpane_platform::ssh::default_ssh_config_path()
        .and_then(|cfg| cfg.parent().map(|dir| dir.join("known_hosts")))
}

pub fn compute_sha256_fingerprint(public_key_blob: &[u8]) -> String {
    let digest = Sha256::digest(public_key_blob);
    format!("SHA256:{}", STANDARD_NO_PAD.encode(digest))
}

fn normalize_key_type(key_type: &str) -> &str {
    match key_type {
        "rsa-sha2-256" | "rsa-sha2-512" => "ssh-rsa",
        other => other,
    }
}

pub fn compute_sha256_fingerprint_from_base64(
    key_blob_base64: &str,
) -> Result<String, EngineError> {
    let raw = STANDARD
        .decode(key_blob_base64.trim())
        .map_err(|e| EngineError::InvalidInput(format!("invalid SSH public key base64: {e}")))?;
    Ok(compute_sha256_fingerprint(&raw))
}

pub fn format_host_pattern(host: &str, port: u16) -> String {
    if port == 22 {
        host.to_string()
    } else {
        format!("[{host}]:{port}")
    }
}

pub fn matches_host_pattern(pattern_field: &str, host: &str, port: u16) -> bool {
    let expected = format_host_pattern(host, port);
    for entry in pattern_field.split(',') {
        let token = entry.trim();
        if token.is_empty() || token.starts_with('!') {
            continue;
        }
        if let Some(rest) = token.strip_prefix("|1|") {
            if matches_hashed_entry(rest, &expected)
                || (port == 22 && matches_hashed_entry(rest, host))
            {
                return true;
            }
            continue;
        }
        if token.eq_ignore_ascii_case(&expected) || (port == 22 && token.eq_ignore_ascii_case(host))
        {
            return true;
        }
    }
    false
}

fn matches_hashed_entry(rest: &str, host_token: &str) -> bool {
    let Some((salt_b64, expected_hmac_b64)) = rest.split_once('|') else {
        return false;
    };
    let Ok(salt) = STANDARD.decode(salt_b64) else {
        return false;
    };
    let Ok(expected_mac) = STANDARD.decode(expected_hmac_b64) else {
        return false;
    };
    let Ok(mut mac) = Hmac::<Sha1>::new_from_slice(&salt) else {
        return false;
    };
    mac.update(host_token.as_bytes());
    mac.verify_slice(&expected_mac).is_ok()
}

pub fn verify_known_hosts_str(
    contents: &str,
    host: &str,
    port: u16,
    key_type: &str,
    key_blob_base64: &str,
) -> Result<HostKeyStatus, EngineError> {
    let actual_fp = compute_sha256_fingerprint_from_base64(key_blob_base64)?;
    let mut mismatch: Option<HostKeyStatus> = None;

    for (idx, raw_line) in contents.lines().enumerate() {
        let line_no = idx + 1;
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.split_whitespace();
        let Some(first) = parts.next() else {
            continue;
        };
        let (hosts_field, line_key_type, line_key_blob) = if first.starts_with('@') {
            if first == "@revoked" {
                continue;
            }
            let Some(hosts) = parts.next() else { continue };
            let Some(kt) = parts.next() else { continue };
            let Some(kb) = parts.next() else { continue };
            (hosts, kt, kb)
        } else {
            let Some(kt) = parts.next() else { continue };
            let Some(kb) = parts.next() else { continue };
            (first, kt, kb)
        };

        if !matches_host_pattern(hosts_field, host, port) {
            continue;
        }
        if let Ok(expected_fp) = compute_sha256_fingerprint_from_base64(line_key_blob) {
            if normalize_key_type(line_key_type) == normalize_key_type(key_type)
                && expected_fp == actual_fp
            {
                return Ok(HostKeyStatus::Trusted);
            }
            if mismatch.is_none() {
                mismatch = Some(HostKeyStatus::Mismatch {
                    host: host.to_string(),
                    port,
                    expected_fingerprint: expected_fp,
                    actual_fingerprint: actual_fp.clone(),
                    line: line_no,
                });
            }
        }
    }

    Ok(mismatch.unwrap_or_else(|| HostKeyStatus::Unknown {
        host: host.to_string(),
        port,
        algorithm: key_type.to_string(),
        fingerprint: actual_fp,
        key_blob_base64: key_blob_base64.to_string(),
    }))
}

pub fn verify_known_hosts_file(
    path: &Path,
    host: &str,
    port: u16,
    key_type: &str,
    key_blob_base64: &str,
) -> Result<HostKeyStatus, EngineError> {
    if !path.exists() {
        let fingerprint = compute_sha256_fingerprint_from_base64(key_blob_base64)?;
        return Ok(HostKeyStatus::Unknown {
            host: host.to_string(),
            port,
            algorithm: key_type.to_string(),
            fingerprint,
            key_blob_base64: key_blob_base64.to_string(),
        });
    }
    let contents = fs::read_to_string(path).map_err(|e| {
        EngineError::Ssh(format!(
            "failed to read known_hosts {}: {e}",
            path.display()
        ))
    })?;
    verify_known_hosts_str(&contents, host, port, key_type, key_blob_base64)
}

pub fn trust_and_save_host_key(
    path: &Path,
    host: &str,
    port: u16,
    key_type: &str,
    key_blob_base64: &str,
) -> Result<(), EngineError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| {
            EngineError::Ssh(format!(
                "failed to create ssh directory {}: {e}",
                parent.display()
            ))
        })?;
    }
    let existing = fs::read_to_string(path).unwrap_or_default();
    let needs_newline = !existing.is_empty() && !existing.ends_with('\n');
    let host_entry = format_host_pattern(host, port);

    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(|e| EngineError::Ssh(format!("failed to open {}: {e}", path.display())))?;

    if needs_newline {
        file.write_all(b"\n")
            .map_err(|e| EngineError::Ssh(format!("failed to write {}: {e}", path.display())))?;
    }
    writeln!(file, "{host_entry} {key_type} {}", key_blob_base64.trim())
        .map_err(|e| EngineError::Ssh(format!("failed to append {}: {e}", path.display())))?;

    #[cfg(unix)]
    let _ = super::perms_unix::set_owner_only_mode(path);
    #[cfg(not(unix))]
    let _ = super::perms_stub::set_owner_only_mode(path);

    Ok(())
}
