use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use podpane_core::model::RuntimeKind;
use podpane_platform::ssh::shell_escape;
use russh::ChannelMsg;
use tokio::sync::mpsc;

use super::TerminalLaunchSpec;
use super::screen::TerminalScreenBuffer;
use crate::error::EngineError;
use crate::ssh::session::SshSession;

#[derive(Debug)]
enum SshPtyCommand {
    Data(Vec<u8>),
    Resize(u16, u16),
    Close,
}

#[derive(Debug)]
pub(crate) struct SshPtyHandle {
    tx: mpsc::UnboundedSender<SshPtyCommand>,
    alive: Arc<AtomicBool>,
}

impl SshPtyHandle {
    pub fn write_bytes(&self, bytes: &[u8]) -> Result<(), EngineError> {
        self.tx
            .send(SshPtyCommand::Data(bytes.to_vec()))
            .map_err(|_| EngineError::Transport("SSH PTY session is closed".to_string()))
    }

    pub fn resize(&self, cols: u16, rows: u16) -> Result<(), EngineError> {
        self.tx
            .send(SshPtyCommand::Resize(cols.max(20), rows.max(4)))
            .map_err(|_| EngineError::Transport("SSH PTY session is closed".to_string()))
    }

    pub fn close(&self) {
        self.alive.store(false, Ordering::SeqCst);
        let _ = self.tx.send(SshPtyCommand::Close);
    }
}

pub(crate) async fn spawn_ssh_pty(
    session: Arc<SshSession>,
    runtime: RuntimeKind,
    spec: &TerminalLaunchSpec,
    cols: u16,
    rows: u16,
    screen: Arc<Mutex<TerminalScreenBuffer>>,
    alive: Arc<AtomicBool>,
) -> Result<SshPtyHandle, EngineError> {
    let channel = session.open_session_channel().await?;
    channel
        .request_pty(
            false,
            "xterm-256color",
            u32::from(cols.max(20)),
            u32::from(rows.max(4)),
            0,
            0,
            &[],
        )
        .await
        .map_err(|e| EngineError::Ssh(format!("SSH request_pty failed: {e}")))?;

    match spec {
        TerminalLaunchSpec::HostShell => {
            channel
                .request_shell(false)
                .await
                .map_err(|e| EngineError::Ssh(format!("SSH request_shell failed: {e}")))?;
        }
        TerminalLaunchSpec::ContainerShell { container_id } => {
            let rt_bin = match runtime {
                RuntimeKind::Docker => "docker",
                RuntimeKind::PodmanRootful | RuntimeKind::PodmanRootless => "podman",
            };
            let cmd = format!(
                "{rt_bin} exec -it {} sh -c 'if command -v bash >/dev/null 2>&1; then exec bash; else exec sh; fi'",
                shell_escape(container_id)
            );
            channel
                .exec(false, cmd.as_bytes())
                .await
                .map_err(|e| EngineError::Ssh(format!("SSH container PTY exec failed: {e}")))?;
        }
    }

    let (mut read_half, write_half) = channel.split();
    let (tx, mut rx) = mpsc::unbounded_channel::<SshPtyCommand>();
    let alive_task = Arc::clone(&alive);

    tokio::spawn(async move {
        loop {
            tokio::select! {
                maybe_msg = read_half.wait() => {
                    match maybe_msg {
                        Some(ChannelMsg::Data { data })
                        | Some(ChannelMsg::ExtendedData { data, .. }) => {
                            if let Ok(mut guard) = screen.lock() {
                                guard.process(&data);
                            }
                        }
                        Some(ChannelMsg::Eof) | Some(ChannelMsg::Close) | None => break,
                        _ => {}
                    }
                }
                maybe_cmd = rx.recv() => {
                    match maybe_cmd {
                        Some(SshPtyCommand::Data(bytes)) => {
                            if write_half.data(&bytes[..]).await.is_err() {
                                break;
                            }
                        }
                        Some(SshPtyCommand::Resize(c, r)) => {
                            let _ = write_half
                                .window_change(u32::from(c), u32::from(r), 0, 0)
                                .await;
                        }
                        Some(SshPtyCommand::Close) | None => {
                            let _ = write_half.eof().await;
                            let _ = write_half.close().await;
                            break;
                        }
                    }
                }
            }
        }
        alive_task.store(false, Ordering::SeqCst);
        if let Ok(mut guard) = screen.lock() {
            guard.bump_revision();
        }
    });

    Ok(SshPtyHandle { tx, alive })
}
