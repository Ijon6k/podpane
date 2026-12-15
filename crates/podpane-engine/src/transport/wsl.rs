use async_trait::async_trait;

use crate::error::EngineError;
use crate::transport::{AsyncEngineStream, StreamConnector};

#[cfg(windows)]
mod windows {
    use std::pin::Pin;
    use std::process::Stdio;
    use std::task::{Context, Poll};

    use podpane_platform::ssh::shell_escape;
    use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
    use tokio::process::{Child, ChildStdin, ChildStdout, Command};

    use crate::error::EngineError;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    pub(super) struct ChildStdioStream {
        child: Child,
        stdin: ChildStdin,
        stdout: ChildStdout,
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

    impl AsyncRead for ChildStdioStream {
        fn poll_read(
            mut self: Pin<&mut Self>,
            cx: &mut Context<'_>,
            buf: &mut ReadBuf<'_>,
        ) -> Poll<std::io::Result<()>> {
            Pin::new(&mut self.stdout).poll_read(cx, buf)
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
        let escaped_sock = shell_escape(socket_path);
        // Prefer socat for raw half-duplex/full-duplex Unix socket bridging; fall back to python3.
        let relay_cmd = format!(
            "sock={escaped_sock}; \
             if command -v socat >/dev/null 2>&1; then exec socat STDIO UNIX-CONNECT:\"$sock\"; \
             elif command -v python3 >/dev/null 2>&1; then exec python3 -u -c 'import os,select,socket,sys; s=socket.socket(socket.AF_UNIX,socket.SOCK_STREAM); s.connect(sys.argv[1]); inf=sys.stdin.buffer.fileno(); outf=sys.stdout.buffer.fileno(); \
             while True: \
               r,_,_=select.select([inf,s],[],[]); \
               if inf in r: \
                 d=os.read(inf,65536); \
                 if not d: s.shutdown(socket.SHUT_WR); break \
                 s.sendall(d) \
               if s in r: \
                 d=s.recv(65536); \
                 if not d: break \
                 os.write(outf,d)' \"$sock\"; \
             else echo 'podpane: neither socat nor python3 found in WSL distro' >&2; exit 127; fi"
        );

        let mut child = Command::new("wsl.exe")
            .creation_flags(CREATE_NO_WINDOW)
            .args(["-d", distro, "--", "sh", "-c", &relay_cmd])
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

        Ok(Box::new(ChildStdioStream {
            child,
            stdin,
            stdout,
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
