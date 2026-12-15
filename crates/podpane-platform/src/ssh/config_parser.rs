use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use crate::error::PlatformError;

const MAX_INCLUDE_DEPTH: usize = 8;

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct SshHostEntry {
    pub alias: String,
    pub hostname: Option<String>,
    pub user: Option<String>,
    pub port: u16,
    pub identity_file: Option<PathBuf>,
    pub proxy_jump: Option<String>,
    pub forward_agent: bool,
    pub server_alive_interval: Option<u16>,
}

impl SshHostEntry {
    fn new(alias: String) -> Self {
        Self {
            alias,
            hostname: None,
            user: None,
            port: 22,
            identity_file: None,
            proxy_jump: None,
            forward_agent: false,
            server_alive_interval: None,
        }
    }
}

pub fn parse_ssh_config_str(content: &str) -> Vec<SshHostEntry> {
    let mut visited = HashSet::new();
    parse_recursive(content, None, 0, &mut visited)
}

pub fn parse_ssh_config_file(path: &Path) -> Result<Vec<SshHostEntry>, PlatformError> {
    let content = fs::read_to_string(path)?;
    let mut visited = HashSet::new();
    if let Ok(canon) = fs::canonicalize(path) {
        visited.insert(canon);
    }
    Ok(parse_recursive(&content, path.parent(), 0, &mut visited))
}

fn parse_recursive(
    content: &str,
    base_dir: Option<&Path>,
    depth: usize,
    visited: &mut HashSet<PathBuf>,
) -> Vec<SshHostEntry> {
    let mut entries: Vec<SshHostEntry> = Vec::new();
    let mut current: Option<Vec<SshHostEntry>> = None;

    for raw_line in content.lines() {
        let line = strip_comment(raw_line).trim();
        if line.is_empty() {
            continue;
        }

        let Some((keyword, value)) = split_directive(line) else {
            continue;
        };

        match keyword.to_ascii_lowercase().as_str() {
            "include" => {
                if depth < MAX_INCLUDE_DEPTH
                    && let Some(dir) = base_dir
                {
                    flush_current(&mut current, &mut entries);
                    for pattern in value.split_whitespace() {
                        for inc_path in resolve_include_paths(dir, pattern) {
                            let canonical = fs::canonicalize(&inc_path).unwrap_or(inc_path.clone());
                            if visited.insert(canonical)
                                && let Ok(inc_content) = fs::read_to_string(&inc_path)
                            {
                                let nested = parse_recursive(
                                    &inc_content,
                                    inc_path.parent(),
                                    depth + 1,
                                    visited,
                                );
                                entries.extend(nested);
                            }
                        }
                    }
                }
            }
            "host" => {
                flush_current(&mut current, &mut entries);
                let hosts: Vec<SshHostEntry> = value
                    .split_whitespace()
                    .filter(|pat| !pat.contains('*') && !pat.contains('?') && !pat.starts_with('!'))
                    .map(|alias| SshHostEntry::new(alias.to_string()))
                    .collect();
                current = if hosts.is_empty() { None } else { Some(hosts) };
            }
            "match" => {
                flush_current(&mut current, &mut entries);
            }
            key => {
                if let Some(group) = current.as_mut() {
                    for entry in group.iter_mut() {
                        apply_directive(entry, key, value);
                    }
                }
            }
        }
    }

    flush_current(&mut current, &mut entries);
    entries
}

fn flush_current(current: &mut Option<Vec<SshHostEntry>>, out: &mut Vec<SshHostEntry>) {
    if let Some(group) = current.take() {
        out.extend(group);
    }
}

fn apply_directive(entry: &mut SshHostEntry, key: &str, value: &str) {
    let val = value.trim().trim_matches('"');
    match key {
        "hostname" => entry.hostname = Some(val.to_string()),
        "user" => entry.user = Some(val.to_string()),
        "port" => {
            if let Ok(port) = val.parse::<u16>() {
                entry.port = port;
            }
        }
        "identityfile" => {
            if entry.identity_file.is_none() {
                entry.identity_file = Some(expand_tilde(val));
            }
        }
        "proxyjump" => {
            if !val.eq_ignore_ascii_case("none") {
                entry.proxy_jump = Some(val.to_string());
            }
        }
        "forwardagent" => {
            entry.forward_agent = val.eq_ignore_ascii_case("yes");
        }
        "serveraliveinterval" => {
            if let Ok(secs) = val.parse::<u16>() {
                entry.server_alive_interval = Some(secs);
            }
        }
        _ => {}
    }
}

fn expand_tilde(path: &str) -> PathBuf {
    if let Some(rest) = path.strip_prefix("~/").or_else(|| path.strip_prefix("~\\"))
        && let Some(home) = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"))
    {
        return PathBuf::from(home).join(rest);
    }
    PathBuf::from(path)
}

fn strip_comment(line: &str) -> &str {
    let mut in_quotes = false;
    for (idx, ch) in line.char_indices() {
        match ch {
            '"' => in_quotes = !in_quotes,
            '#' if !in_quotes => return &line[..idx],
            _ => {}
        }
    }
    line
}

fn split_directive(line: &str) -> Option<(&str, &str)> {
    let pos = line.find(|c: char| c.is_whitespace() || c == '=')?;
    let key = line[..pos].trim();
    let rest = line[pos..].trim_start_matches(|c: char| c.is_whitespace() || c == '=');
    if key.is_empty() || rest.is_empty() {
        return None;
    }
    Some((key, rest))
}

fn resolve_include_paths(base_dir: &Path, pattern: &str) -> Vec<PathBuf> {
    let candidate = expand_tilde(pattern);
    let full = if candidate.is_absolute() {
        candidate
    } else {
        base_dir.join(candidate)
    };

    let Some(file_name) = full.file_name().and_then(|n| n.to_str()) else {
        return Vec::new();
    };
    if !file_name.contains('*') {
        return if full.is_file() {
            vec![full]
        } else {
            Vec::new()
        };
    }

    let Some(parent) = full.parent() else {
        return Vec::new();
    };
    let Ok(read_dir) = fs::read_dir(parent) else {
        return Vec::new();
    };

    let (prefix, suffix) = file_name.split_once('*').unwrap_or((file_name, ""));
    let mut matched: Vec<PathBuf> = read_dir
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|name| name.starts_with(prefix) && name.ends_with(suffix))
        })
        .collect();
    matched.sort();
    matched
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    use super::{parse_ssh_config_file, parse_ssh_config_str};

    #[test]
    fn parses_hosts_ignores_wildcards_and_supports_proxyjump() {
        let cfg = r#"
# Global defaults
Host *
  ServerAliveInterval 15

Host prod-sgp-01
  HostName 203.0.113.10
  User deploy
  Port 2222
  IdentityFile ~/.ssh/id_ed25519
  ProxyJump bastion-01
  ServerAliveInterval 30

Host staging-fra-02
  HostName 198.51.100.20
  User ubuntu
"#;

        let entries = parse_ssh_config_str(cfg);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].alias, "prod-sgp-01");
        assert_eq!(entries[0].hostname.as_deref(), Some("203.0.113.10"));
        assert_eq!(entries[0].user.as_deref(), Some("deploy"));
        assert_eq!(entries[0].port, 2222);
        assert_eq!(entries[0].proxy_jump.as_deref(), Some("bastion-01"));
        assert_eq!(entries[0].server_alive_interval, Some(30));
        assert!(!entries[0].forward_agent);

        assert_eq!(entries[1].alias, "staging-fra-02");
        assert_eq!(entries[1].port, 22);
    }

    #[test]
    fn resolves_recursive_include_and_blocks_cycles() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(1);
        let dir = std::env::temp_dir().join(format!("podpane_ssh_test_{nanos}"));
        let conf_d = dir.join("conf.d");
        fs::create_dir_all(&conf_d).expect("create temp ssh test dir");

        let main_cfg = dir.join("config");
        let sub_cfg = conf_d.join("01-prod.conf");
        fs::write(
            &main_cfg,
            "Include conf.d/*.conf\nHost local-box\n  HostName 10.0.0.2\n",
        )
        .expect("write main ssh config");
        fs::write(
            &sub_cfg,
            "Include ../config\nHost included-host\n  HostName 192.0.2.5\n",
        )
        .expect("write sub ssh config");

        let entries = parse_ssh_config_file(&main_cfg).expect("parse main ssh config");
        let aliases: Vec<&str> = entries.iter().map(|e| e.alias.as_str()).collect();
        assert!(aliases.contains(&"included-host"));
        assert!(aliases.contains(&"local-box"));

        let _ = fs::remove_dir_all(&dir);
    }
}
