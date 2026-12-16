use async_trait::async_trait;

use crate::error::EngineError;
use crate::transport::{AsyncEngineStream, StreamConnector};

#[cfg(windows)]
const PY_SOCKET_BRIDGE: &str = "\
import os, select, socket, sys
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.connect(sys.argv[1])
inf = sys.stdin.buffer.fileno()
outf = sys.stdout.buffer.fileno()
eof_stdin = False
while True:
    watch = [s] if eof_stdin else [inf, s]
    r, _, _ = select.select(watch, [], [])
    if inf in r:
        d = os.read(inf, 65536)
        if not d:
            try:
                s.shutdown(socket.SHUT_WR)
            except OSError:
                pass
            eof_stdin = True
        else:
            s.sendall(d)
    if s in r:
        d = s.recv(65536)
        if not d:
            break
        os.write(outf, d)
";

pub fn build_wsl_relay_command(socket_path: &str) -> String {
    // Keep zero double quotes and single-line structure so Windows wsl.exe argv
    // quoting never corrupts variables or Python code. Positional args supply:
    //   $1 = socket path, $2 = base64-encoded python3 bridge script.
    let dial_stdio_chain = if socket_path.to_ascii_lowercase().contains("podman") {
        "elif command -v podman >/dev/null 2>&1; then exec podman system dial-stdio; elif command -v docker >/dev/null 2>&1; then exec docker system dial-stdio;"
    } else {
        "elif command -v docker >/dev/null 2>&1; then exec docker system dial-stdio; elif command -v podman >/dev/null 2>&1; then exec podman system dial-stdio;"
    };

    format!(
        "if command -v socat >/dev/null 2>&1; then exec socat STDIO UNIX-CONNECT:$1; elif command -v python3 >/dev/null 2>&1; then exec python3 -u -c 'import base64,sys;exec(base64.b64decode(sys.argv[2]))' $1 $2; {dial_stdio_chain} else echo 'podpane: no socat, python3, podman, or docker dial-stdio found in WSL distro' >&2; exit 127; fi"
    )
}

#[cfg(windows)]
mod windows {
    use std::pin::Pin;
    use std::process::Stdio;
    use std::sync::{Arc, Mutex};
    use std::task::{Context, Poll};

    use base64::Engine as _;
    use base64::engine::general_purpose::STANDARD;
    use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, ReadBuf};
    use tokio::process::{Child, ChildStdin, ChildStdout, Command};

    use super::{PY_SOCKET_BRIDGE, build_wsl_relay_command};
    use crate::error::EngineError;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const MAX_STDERR_BYTES: usize = 4096;

    pub(super) struct ChildStdioStream {
        child: Child,
        stdin: ChildStdin,
        stdout: ChildStdout,
        stderr_buf: Arc<Mutex<String>>,
        received_any_bytes: bool,
    }

    impl std::fmt::Debug for ChildStdioStream {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.debug_struct("ChildStdioStream")
                .field("pid", &self.child.id())
                .finish_non_exhaustive()
        }
    }

    impl Drop for ChildStdioStream {
        fn drop(&mut self) {
            let _ = self.child.start_kill();
        }
    }

    impl ChildStdioStream {
        fn failure_detail(&mut self) -> Option<String> {
            let stderr_text = self
                .stderr_buf
                .lock()
                .map(|s| s.trim().to_string())
                .unwrap_or_default();
            if !stderr_text.is_empty() {
                return Some(format!("WSL relay failed: {stderr_text}"));
            }
            if let Ok(Some(status)) = self.child.try_wait()
                && !status.success()
            {
                return Some(format!("WSL relay exited with status {status}"));
            }
            None
        }
    }

    impl AsyncRead for ChildStdioStream {
        fn poll_read(
            mut self: Pin<&mut Self>,
            cx: &mut Context<'_>,
            buf: &mut ReadBuf<'_>,
        ) -> Poll<std::io::Result<()>> {
            let before = buf.filled().len();
            match Pin::new(&mut self.stdout).poll_read(cx, buf) {
                Poll::Ready(Ok(())) => {
                    if buf.filled().len() > before {
                        self.received_any_bytes = true;
                        Poll::Ready(Ok(()))
                    } else if !self.received_any_bytes
                        && let Some(detail) = self.failure_detail()
                    {
                        Poll::Ready(Err(std::io::Error::new(
                            std::io::ErrorKind::BrokenPipe,
                            detail,
                        )))
                    } else {
                        Poll::Ready(Ok(()))
                    }
                }
                Poll::Ready(Err(err)) => {
                    if let Some(detail) = self.failure_detail() {
                        Poll::Ready(Err(std::io::Error::new(err.kind(), detail)))
                    } else {
                        Poll::Ready(Err(err))
                    }
                }
                Poll::Pending => Poll::Pending,
            }
        }
    }

    impl AsyncWrite for ChildStdioStream {
        fn poll_write(
            mut self: Pin<&mut Self>,
            cx: &mut Context<'_>,
            buf: &[u8],
        ) -> Poll<std::io::Result<usize>> {
            Pin::new(&mut self.stdin).poll_write(cx, buf)
        }

        fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
            Pin::new(&mut self.stdin).poll_flush(cx)
        }

        fn poll_shutdown(
            mut self: Pin<&mut Self>,
            cx: &mut Context<'_>,
        ) -> Poll<std::io::Result<()>> {
            Pin::new(&mut self.stdin).poll_shutdown(cx)
        }
    }

    pub(super) async fn connect_wsl(
        distro: &str,
        socket_path: &str,
    ) -> Result<Box<dyn crate::transport::AsyncEngineStream>, EngineError> {
        let relay_cmd = build_wsl_relay_command(socket_path);
        let py_b64 = STANDARD.encode(PY_SOCKET_BRIDGE.as_bytes());

        let mut child = Command::new("wsl.exe")
            .creation_flags(CREATE_NO_WINDOW)
            .args([
                "-d",
                distro,
                "-e",
                "sh",
                "-c",
                &relay_cmd,
                "podpane-relay",
                socket_path,
                &py_b64,
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| EngineError::Transport(format!("failed to spawn wsl.exe relay: {e}")))?;

        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| EngineError::Transport("wsl relay missing stdin pipe".into()))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| EngineError::Transport("wsl relay missing stdout pipe".into()))?;
        let stderr_buf = Arc::new(Mutex::new(String::new()));
        if let Some(mut stderr) = child.stderr.take() {
            let captured = Arc::clone(&stderr_buf);
            tokio::spawn(async move {
                let mut tmp = [0_u8; 1024];
                let mut total = 0_usize;
                loop {
                    match stderr.read(&mut tmp).await {
                        Ok(0) | Err(_) => break,
                        Ok(n) => {
                            let take = n.min(MAX_STDERR_BYTES.saturating_sub(total));
                            if take == 0 {
                                break;
                            }
                            let chunk = String::from_utf8_lossy(&tmp[..take]);
                            if let Ok(mut guard) = captured.lock() {
                                guard.push_str(&chunk);
                            }
                            total = total.saturating_add(take);
                        }
                    }
                }
            });
        }

        Ok(Box::new(ChildStdioStream {
            child,
            stdin,
            stdout,
            stderr_buf,
            received_any_bytes: false,
        }))
    }
}

#[derive(Debug, Clone)]
pub struct WslRelayConnector {
    distro_name: String,
    socket_path: String,
}

impl WslRelayConnector {
    pub fn new(distro_name: impl Into<String>, socket_path: impl Into<String>) -> Self {
        Self {
            distro_name: distro_name.into(),
            socket_path: socket_path.into(),
        }
    }

    pub fn distro_name(&self) -> &str {
        &self.distro_name
    }

    pub fn socket_path(&self) -> &str {
        &self.socket_path
    }
}

#[async_trait]
impl StreamConnector for WslRelayConnector {
    async fn connect(&self) -> Result<Box<dyn AsyncEngineStream>, EngineError> {
        #[cfg(windows)]
        {
            windows::connect_wsl(&self.distro_name, &self.socket_path).await
        }
        #[cfg(not(windows))]
        {
            Err(EngineError::Transport(
                "WSL2 transport is only available on Windows".into(),
            ))
        }
    }

    fn endpoint_label(&self) -> String {
        format!("wsl://{}{}", self.distro_name, self.socket_path)
    }
}
