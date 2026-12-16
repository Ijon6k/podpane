mod local_pty;
pub mod screen;
mod ssh_pty;

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use podpane_core::model::HostProfile;
use tokio::runtime::Runtime;

use self::local_pty::{LocalPtyHandle, spawn_local_pty};
use self::screen::TerminalScreenBuffer;
pub use self::screen::{TerminalColor, TerminalScreenSnapshot, TerminalSpan};
use self::ssh_pty::{SshPtyHandle, spawn_ssh_pty};
use crate::error::EngineError;
use crate::ssh::session::SshSession;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TerminalLaunchSpec {
    HostShell,
    ContainerShell { container_id: String },
}

#[derive(Debug)]
enum LivePtyBackend {
    Local(LocalPtyHandle),
    Ssh(SshPtyHandle),
}

#[derive(Debug)]
struct LivePtySession {
    backend: LivePtyBackend,
    screen: Arc<Mutex<TerminalScreenBuffer>>,
    alive: Arc<AtomicBool>,
}

impl LivePtySession {
    fn write_bytes(&self, bytes: &[u8]) -> Result<(), EngineError> {
        match &self.backend {
            LivePtyBackend::Local(h) => h.write_bytes(bytes),
            LivePtyBackend::Ssh(h) => h.write_bytes(bytes),
        }
    }

    fn resize(&self, cols: u16, rows: u16) -> Result<(), EngineError> {
        if let Ok(mut guard) = self.screen.lock() {
            guard.resize(cols, rows);
        }
        match &self.backend {
            LivePtyBackend::Local(h) => h.resize(cols, rows),
            LivePtyBackend::Ssh(h) => h.resize(cols, rows),
        }
    }

    fn snapshot(&self) -> Option<TerminalScreenSnapshot> {
        let alive = self.alive.load(Ordering::SeqCst);
        self.screen.lock().ok().map(|g| g.snapshot(alive))
    }

    fn close(&self) {
        self.alive.store(false, Ordering::SeqCst);
        match &self.backend {
            LivePtyBackend::Local(h) => h.close(),
            LivePtyBackend::Ssh(h) => h.close(),
        }
    }
}

#[derive(Debug, Default)]
pub struct TerminalRegistry {
    sessions: Mutex<HashMap<String, Arc<LivePtySession>>>,
}

impl TerminalRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn has_alive_session(&self, slug: &str) -> bool {
        self.sessions
            .lock()
            .ok()
            .and_then(|g| g.get(slug).cloned())
            .is_some_and(|s| s.alive.load(Ordering::SeqCst))
    }

    pub fn open_local(
        &self,
        slug: &str,
        profile: &HostProfile,
        spec: &TerminalLaunchSpec,
        cols: u16,
        rows: u16,
    ) -> Result<TerminalScreenSnapshot, EngineError> {
        let cols = cols.max(40);
        let rows = rows.max(8);
        let screen = Arc::new(Mutex::new(TerminalScreenBuffer::new(cols, rows)));
        let alive = Arc::new(AtomicBool::new(true));
        let handle = spawn_local_pty(
            profile,
            spec,
            cols,
            rows,
            Arc::clone(&screen),
            Arc::clone(&alive),
        )?;
        let session = Arc::new(LivePtySession {
            backend: LivePtyBackend::Local(handle),
            screen,
            alive,
        });
        let snap = session
            .snapshot()
            .unwrap_or_else(|| TerminalScreenBuffer::new(cols, rows).snapshot(true));
        if let Ok(mut guard) = self.sessions.lock() {
            if let Some(prev) = guard.insert(slug.to_string(), session) {
                prev.close();
            }
        }
        Ok(snap)
    }

    pub fn open_ssh(
        &self,
        runtime: &Runtime,
        slug: &str,
        ssh_session: Arc<SshSession>,
        runtime_kind: podpane_core::model::RuntimeKind,
        spec: &TerminalLaunchSpec,
        (cols, rows): (u16, u16),
    ) -> Result<TerminalScreenSnapshot, EngineError> {
        let cols = cols.max(40);
        let rows = rows.max(8);
        let screen = Arc::new(Mutex::new(TerminalScreenBuffer::new(cols, rows)));
        let alive = Arc::new(AtomicBool::new(true));
        let spec_owned = spec.clone();
        let screen_for_task = Arc::clone(&screen);
        let alive_for_task = Arc::clone(&alive);
        let handle = runtime.block_on(async move {
            spawn_ssh_pty(
                ssh_session,
                runtime_kind,
                &spec_owned,
                cols,
                rows,
                screen_for_task,
                alive_for_task,
            )
            .await
        })?;
        let session = Arc::new(LivePtySession {
            backend: LivePtyBackend::Ssh(handle),
            screen,
            alive,
        });
        let snap = session
            .snapshot()
            .unwrap_or_else(|| TerminalScreenBuffer::new(cols, rows).snapshot(true));
        if let Ok(mut guard) = self.sessions.lock() {
            if let Some(prev) = guard.insert(slug.to_string(), session) {
                prev.close();
            }
        }
        Ok(snap)
    }

    pub fn write_bytes(&self, slug: &str, bytes: &[u8]) -> Result<(), EngineError> {
        let session = self
            .sessions
            .lock()
            .ok()
            .and_then(|g| g.get(slug).cloned())
            .ok_or_else(|| EngineError::Transport("Terminal session not active".to_string()))?;
        session.write_bytes(bytes)
    }

    pub fn resize(&self, slug: &str, cols: u16, rows: u16) -> Result<(), EngineError> {
        let session = self.sessions.lock().ok().and_then(|g| g.get(slug).cloned());
        if let Some(s) = session {
            s.resize(cols, rows)?;
        }
        Ok(())
    }

    pub fn snapshot(&self, slug: &str) -> Option<TerminalScreenSnapshot> {
        let session = self
            .sessions
            .lock()
            .ok()
            .and_then(|g| g.get(slug).cloned())?;
        session.snapshot()
    }

    pub fn close(&self, slug: &str) {
        if let Ok(mut guard) = self.sessions.lock()
            && let Some(prev) = guard.remove(slug)
        {
            prev.close();
        }
    }

    pub fn close_all(&self) {
        if let Ok(mut guard) = self.sessions.lock() {
            for (_, sess) in guard.drain() {
                sess.close();
            }
        }
    }
}
