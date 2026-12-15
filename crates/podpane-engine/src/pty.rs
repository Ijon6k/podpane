use std::collections::VecDeque;

use podpane_core::model::HostId;

pub const DEFAULT_SCROLLBACK_LINES: usize = 5_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SessionKind {
    ContainerShell,
    ContainerLogs,
    StackLogs,
    EnvInspector,
    HostShell,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SessionKey {
    pub host_id: HostId,
    pub kind: SessionKind,
    pub target_id: String,
}

impl SessionKey {
    pub fn new(host_id: HostId, kind: SessionKind, target_id: impl Into<String>) -> Self {
        Self {
            host_id,
            kind,
            target_id: target_id.into(),
        }
    }

    pub fn slug(&self) -> String {
        let kind_tag = match self.kind {
            SessionKind::ContainerShell => "shell",
            SessionKind::ContainerLogs => "logs",
            SessionKind::StackLogs => "stack-logs",
            SessionKind::EnvInspector => "env",
            SessionKind::HostShell => "host",
        };
        format!("{}:{}:{}", self.host_id.as_str(), kind_tag, self.target_id)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnvEntry {
    pub key: String,
    pub value: String,
    pub is_secret: bool,
    pub revealed: bool,
}

impl EnvEntry {
    pub fn new(key: impl Into<String>, value: impl Into<String>) -> Self {
        let key = key.into();
        let is_secret = is_sensitive_env_key(&key);
        Self {
            key,
            value: value.into(),
            is_secret,
            revealed: false,
        }
    }

    pub fn display_value(&self) -> &str {
        if self.is_secret && !self.revealed {
            "••••••••"
        } else {
            &self.value
        }
    }
}

pub fn is_sensitive_env_key(key: &str) -> bool {
    let upper = key.to_ascii_uppercase();
    [
        "SECRET",
        "TOKEN",
        "PASSWORD",
        "PASSWD",
        "API_KEY",
        "PRIVATE_KEY",
        "DSN",
        "CREDENTIAL",
        "AUTH",
    ]
    .iter()
    .any(|needle| upper.contains(needle))
}

#[derive(Debug, Clone)]
pub struct TerminalSession {
    pub key: SessionKey,
    pub title: String,
    pub scrollback: VecDeque<String>,
    pub max_lines: usize,
    pub paused: bool,
    pub follow: bool,
    pub search_query: String,
    pub cols: u16,
    pub rows: u16,
    pub env_entries: Vec<EnvEntry>,
    pub alive: bool,
}

impl TerminalSession {
    pub fn new(key: SessionKey, title: impl Into<String>, max_lines: usize) -> Self {
        Self {
            key,
            title: title.into(),
            scrollback: VecDeque::new(),
            max_lines: max_lines.max(100),
            paused: false,
            follow: true,
            search_query: String::new(),
            cols: 120,
            rows: 30,
            env_entries: Vec::new(),
            alive: true,
        }
    }

    pub fn push_line(&mut self, line: impl Into<String>) {
        if self.paused {
            return;
        }
        while self.scrollback.len() >= self.max_lines {
            self.scrollback.pop_front();
        }
        self.scrollback.push_back(line.into());
    }

    pub fn visible_lines(&self) -> Vec<&str> {
        if self.search_query.is_empty() {
            return self.scrollback.iter().map(String::as_str).collect();
        }
        let needle = self.search_query.to_ascii_lowercase();
        self.scrollback
            .iter()
            .map(String::as_str)
            .filter(|line| line.to_ascii_lowercase().contains(&needle))
            .collect()
    }
}

#[derive(Debug, Clone)]
pub struct SessionMultiplexer {
    sessions: Vec<TerminalSession>,
    active: Option<SessionKey>,
    max_lines: usize,
}

impl Default for SessionMultiplexer {
    fn default() -> Self {
        Self::new(DEFAULT_SCROLLBACK_LINES)
    }
}

impl SessionMultiplexer {
    pub fn new(max_lines: usize) -> Self {
        Self {
            sessions: Vec::new(),
            active: None,
            max_lines: max_lines.max(100),
        }
    }

    pub fn open_or_focus(
        &mut self,
        key: SessionKey,
        title: impl Into<String>,
    ) -> &mut TerminalSession {
        if let Some(idx) = self.sessions.iter().position(|s| s.key == key) {
            self.active = Some(key);
            return &mut self.sessions[idx];
        }
        let session = TerminalSession::new(key.clone(), title, self.max_lines);
        self.sessions.push(session);
        self.active = Some(key);
        let last = self.sessions.len() - 1;
        &mut self.sessions[last]
    }

    pub fn push_line(&mut self, key: &SessionKey, line: impl Into<String>) {
        if let Some(session) = self.sessions.iter_mut().find(|s| &s.key == key) {
            session.push_line(line);
        }
    }

    pub fn set_env_entries(&mut self, key: &SessionKey, entries: Vec<EnvEntry>) {
        if let Some(session) = self.sessions.iter_mut().find(|s| &s.key == key) {
            session.env_entries = entries;
        }
    }

    pub fn toggle_env_reveal(&mut self, key: &SessionKey, env_key: &str) -> bool {
        if let Some(session) = self.sessions.iter_mut().find(|s| &s.key == key)
            && let Some(entry) = session.env_entries.iter_mut().find(|e| e.key == env_key)
        {
            entry.revealed = !entry.revealed;
            return entry.revealed;
        }
        false
    }

    pub fn toggle_pause(&mut self, key: &SessionKey) -> bool {
        if let Some(session) = self.sessions.iter_mut().find(|s| &s.key == key) {
            session.paused = !session.paused;
            return session.paused;
        }
        false
    }

    pub fn toggle_follow(&mut self, key: &SessionKey) -> bool {
        if let Some(session) = self.sessions.iter_mut().find(|s| &s.key == key) {
            session.follow = !session.follow;
            return session.follow;
        }
        false
    }

    pub fn set_search(&mut self, key: &SessionKey, query: impl Into<String>) {
        if let Some(session) = self.sessions.iter_mut().find(|s| &s.key == key) {
            session.search_query = query.into();
        }
    }

    pub fn clear_lines(&mut self, key: &SessionKey) {
        if let Some(session) = self.sessions.iter_mut().find(|s| &s.key == key) {
            session.scrollback.clear();
        }
    }

    pub fn resize(&mut self, key: &SessionKey, cols: u16, rows: u16) {
        if let Some(session) = self.sessions.iter_mut().find(|s| &s.key == key) {
            session.cols = cols.max(20);
            session.rows = rows.max(5);
        }
    }

    pub fn close(&mut self, key: &SessionKey) -> bool {
        let Some(idx) = self.sessions.iter().position(|s| &s.key == key) else {
            return false;
        };
        self.sessions.remove(idx);
        if self.active.as_ref() == Some(key) {
            self.active = self.sessions.first().map(|s| s.key.clone());
        }
        true
    }

    pub fn close_all(&mut self) {
        self.sessions.clear();
        self.active = None;
    }

    pub fn sessions(&self) -> &[TerminalSession] {
        &self.sessions
    }

    pub fn active_key(&self) -> Option<&SessionKey> {
        self.active.as_ref()
    }

    pub fn active_session(&self) -> Option<&TerminalSession> {
        self.active
            .as_ref()
            .and_then(|k| self.sessions.iter().find(|s| &s.key == k))
            .or_else(|| self.sessions.first())
    }

    pub fn set_active(&mut self, key: &SessionKey) -> bool {
        if self.sessions.iter().any(|s| &s.key == key) {
            self.active = Some(key.clone());
            return true;
        }
        false
    }
}
