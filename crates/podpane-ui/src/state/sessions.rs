use podpane_engine::{SessionKey, SessionKind};

use super::AppState;
use super::types::{DrawerEnvRow, DrawerSession, DrawerSessionKind};

impl AppState {
    pub fn open_session(&mut self, key: SessionKey, title: impl Into<String>) {
        self.multiplexer.open_or_focus(key, title);
        self.drawer_expanded = true;
        self.sync_sessions_from_multiplexer();
    }

    pub fn push_session_line(&mut self, key: &SessionKey, line: impl Into<String>) {
        self.multiplexer.push_line(key, line);
        self.sync_sessions_from_multiplexer();
    }

    pub fn toggle_session_pause(&mut self, session_id: &str) {
        if let Some(key) = self.session_key_by_slug(session_id) {
            self.multiplexer.toggle_pause(&key);
            self.sync_sessions_from_multiplexer();
        }
    }

    pub fn toggle_session_follow(&mut self, session_id: &str) {
        if let Some(key) = self.session_key_by_slug(session_id) {
            self.multiplexer.toggle_follow(&key);
            self.sync_sessions_from_multiplexer();
        }
    }

    pub fn clear_session_lines(&mut self, session_id: &str) {
        if let Some(key) = self.session_key_by_slug(session_id) {
            self.multiplexer.clear_lines(&key);
            self.sync_sessions_from_multiplexer();
        }
    }

    pub fn toggle_env_reveal(&mut self, session_id: &str, env_key: &str) {
        if let Some(key) = self.session_key_by_slug(session_id) {
            self.multiplexer.toggle_env_reveal(&key, env_key);
            self.sync_sessions_from_multiplexer();
        }
    }

    pub fn close_session(&mut self, id: &str) {
        if let Some(engine) = &self.engine {
            engine.close_pty(id);
        }
        self.terminal_screens.remove(id);
        if let Some(key) = self.session_key_by_slug(id) {
            self.multiplexer.close(&key);
            self.sync_sessions_from_multiplexer();
        } else {
            self.sessions.retain(|s| s.id != id);
            if self.active_session_id.as_deref() == Some(id) {
                self.active_session_id = self.sessions.first().map(|s| s.id.clone());
            }
        }
    }

    pub fn close_all_sessions(&mut self) {
        if let Some(engine) = &self.engine {
            engine.close_all_ptys();
        }
        self.terminal_screens.clear();
        self.multiplexer.close_all();
        self.sessions.clear();
        self.active_session_id = None;
    }

    fn session_key_by_slug(&self, slug: &str) -> Option<SessionKey> {
        self.multiplexer
            .sessions()
            .iter()
            .find(|s| s.key.slug() == slug)
            .map(|s| s.key.clone())
    }

    pub fn sync_sessions_from_multiplexer(&mut self) {
        self.sessions = self
            .multiplexer
            .sessions()
            .iter()
            .map(|s| {
                let id = s.key.slug();
                let default_cwd = if s.key.kind == SessionKind::HostShell {
                    "~"
                } else {
                    "/"
                };
                let cwd = self
                    .session_cwds
                    .get(&id)
                    .cloned()
                    .unwrap_or_else(|| default_cwd.to_string());
                DrawerSession {
                    id,
                    target_id: s.key.target_id.clone(),
                    title: s.title.clone(),
                    kind: match s.key.kind {
                        SessionKind::ContainerShell => DrawerSessionKind::Terminal,
                        SessionKind::ContainerLogs => DrawerSessionKind::Logs,
                        SessionKind::StackLogs => DrawerSessionKind::StackLogs,
                        SessionKind::EnvInspector => DrawerSessionKind::Env,
                        SessionKind::HostShell => DrawerSessionKind::HostShell,
                    },
                    lines: s.visible_lines().into_iter().map(str::to_string).collect(),
                    cwd,
                    paused: s.paused,
                    follow: s.follow,
                    env_rows: s
                        .env_entries
                        .iter()
                        .map(|e| DrawerEnvRow {
                            key: e.key.clone(),
                            display_value: e.display_value().to_string(),
                            is_secret: e.is_secret,
                            revealed: e.revealed,
                        })
                        .collect(),
                }
            })
            .collect();
        self.active_session_id = self
            .multiplexer
            .active_key()
            .map(SessionKey::slug)
            .or_else(|| self.sessions.first().map(|s| s.id.clone()));
    }

    pub fn toggle_monitoring_stack(&mut self, stack_name: &str) {
        if !self.collapsed_monitoring_stacks.remove(stack_name) {
            self.collapsed_monitoring_stacks
                .insert(stack_name.to_string());
        }
    }
}
