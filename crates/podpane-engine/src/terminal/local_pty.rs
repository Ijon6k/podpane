use std::io::{Read as _, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use podpane_core::model::{HostProfile, HostTransport, RuntimeKind};
use portable_pty::{CommandBuilder, MasterPty, PtySize, native_pty_system};

use super::TerminalLaunchSpec;
use super::screen::TerminalScreenBuffer;
use crate::error::EngineError;

pub(crate) struct LocalPtyHandle {
    master: Mutex<Box<dyn MasterPty + Send>>,
    writer: Mutex<Box<dyn Write + Send>>,
    alive: Arc<AtomicBool>,
}

impl std::fmt::Debug for LocalPtyHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LocalPtyHandle")
            .field("alive", &self.alive.load(Ordering::Relaxed))
            .finish_non_exhaustive()
    }
}

impl LocalPtyHandle {
    pub fn write_bytes(&self, bytes: &[u8]) -> Result<(), EngineError> {
        let mut w = self
            .writer
            .lock()
            .map_err(|_| EngineError::Transport("PTY writer lock poisoned".to_string()))?;
        w.write_all(bytes)
            .and_then(|()| w.flush())
            .map_err(|e| EngineError::Transport(format!("Failed writing to PTY: {e}")))
    }

    pub fn resize(&self, cols: u16, rows: u16) -> Result<(), EngineError> {
        let m = self
            .master
            .lock()
            .map_err(|_| EngineError::Transport("PTY master lock poisoned".to_string()))?;
        m.resize(PtySize {
            rows: rows.max(4),
            cols: cols.max(20),
            pixel_width: 0,
            pixel_height: 0,
        })
        .map_err(|e| EngineError::Transport(format!("Failed resizing PTY: {e}")))
    }

    pub fn close(&self) {
        self.alive.store(false, Ordering::SeqCst);
    }
}

pub(crate) fn spawn_local_pty(
    profile: &HostProfile,
    spec: &TerminalLaunchSpec,
    cols: u16,
    rows: u16,
    screen: Arc<Mutex<TerminalScreenBuffer>>,
    alive: Arc<AtomicBool>,
) -> Result<LocalPtyHandle, EngineError> {
    let cmd = build_local_pty_command(profile, spec)?;
    let pty_system = native_pty_system();
    let pair = pty_system
        .openpty(PtySize {
            rows: rows.max(4),
            cols: cols.max(20),
            pixel_width: 0,
            pixel_height: 0,
        })
        .map_err(|e| EngineError::Transport(format!("Failed to open native PTY: {e}")))?;

    let mut child = pair
        .slave
        .spawn_command(cmd)
        .map_err(|e| EngineError::Transport(format!("Failed to spawn PTY shell: {e}")))?;
    drop(pair.slave);

    let mut reader = pair
        .master
        .try_clone_reader()
        .map_err(|e| EngineError::Transport(format!("Failed to clone PTY reader: {e}")))?;
    let writer = pair
        .master
        .take_writer()
        .map_err(|e| EngineError::Transport(format!("Failed to take PTY writer: {e}")))?;

    let alive_reader = Arc::clone(&alive);
    let screen_reader = Arc::clone(&screen);
    std::thread::Builder::new()
        .name("podpane-pty-reader".to_string())
        .spawn(move || {
            let mut buf = [0_u8; 8192];
            loop {
                match reader.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        if let Ok(mut guard) = screen_reader.lock() {
                            guard.process(&buf[..n]);
                        }
                    }
                }
            }
            let _ = child.kill();
            let _ = child.wait();
            alive_reader.store(false, Ordering::SeqCst);
            if let Ok(mut guard) = screen_reader.lock() {
                guard.bump_revision();
            }
        })
        .map_err(|e| EngineError::Transport(format!("Failed spawning PTY reader thread: {e}")))?;

    Ok(LocalPtyHandle {
        master: Mutex::new(pair.master),
        writer: Mutex::new(writer),
        alive,
    })
}

fn runtime_binary(runtime: RuntimeKind) -> &'static str {
    match runtime {
        RuntimeKind::Docker => "docker",
        RuntimeKind::PodmanRootful | RuntimeKind::PodmanRootless => "podman",
    }
}

fn interactive_container_shell_script() -> &'static str {
    "if command -v bash >/dev/null 2>&1; then exec bash; else exec sh; fi"
}

fn build_local_pty_command(
    profile: &HostProfile,
    spec: &TerminalLaunchSpec,
) -> Result<CommandBuilder, EngineError> {
    let rt_bin = runtime_binary(profile.runtime);
    match &profile.transport {
        HostTransport::WslDistro { distro_name, .. } => {
            let mut cmd = CommandBuilder::new("wsl.exe");
            cmd.args(["-d", distro_name]);
            if let TerminalLaunchSpec::ContainerShell { container_id } = spec {
                cmd.args([
                    "-e",
                    rt_bin,
                    "exec",
                    "-it",
                    container_id,
                    "sh",
                    "-c",
                    interactive_container_shell_script(),
                ]);
            }
            cmd.env("TERM", "xterm-256color");
            Ok(cmd)
        }
        #[cfg(unix)]
        HostTransport::LocalUnixSocket { .. } => {
            let mut cmd = match spec {
                TerminalLaunchSpec::HostShell => {
                    let shell = std::env::var("SHELL")
                        .ok()
                        .filter(|s| !s.trim().is_empty())
                        .unwrap_or_else(|| "/bin/sh".to_string());
                    CommandBuilder::new(shell)
                }
                TerminalLaunchSpec::ContainerShell { container_id } => {
                    let mut c = CommandBuilder::new(rt_bin);
                    c.args([
                        "exec",
                        "-it",
                        container_id,
                        "sh",
                        "-c",
                        interactive_container_shell_script(),
                    ]);
                    c
                }
            };
            cmd.env("TERM", "xterm-256color");
            Ok(cmd)
        }
        #[cfg(windows)]
        HostTransport::WindowsNamedPipe { .. } => {
            let mut cmd = match spec {
                TerminalLaunchSpec::HostShell => CommandBuilder::new("powershell.exe"),
                TerminalLaunchSpec::ContainerShell { container_id } => {
                    let mut c = CommandBuilder::new(rt_bin);
                    c.args([
                        "exec",
                        "-it",
                        container_id,
                        "sh",
                        "-c",
                        interactive_container_shell_script(),
                    ]);
                    c
                }
            };
            cmd.env("TERM", "xterm-256color");
            Ok(cmd)
        }
        #[allow(unreachable_patterns)]
        _ => Err(EngineError::Transport(
            "Local PTY cannot be spawned for this host transport".to_string(),
        )),
    }
}
