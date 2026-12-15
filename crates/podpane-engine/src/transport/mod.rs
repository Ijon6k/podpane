#[cfg(windows)]
pub mod npipe;
pub mod ssh;
#[cfg(unix)]
pub mod unix;
pub mod wsl;

use async_trait::async_trait;
use tokio::io::{AsyncRead, AsyncWrite};

use crate::error::EngineError;

pub trait AsyncEngineStream: AsyncRead + AsyncWrite + Unpin + Send {}

impl<T> AsyncEngineStream for T where T: AsyncRead + AsyncWrite + Unpin + Send {}

#[async_trait]
pub trait StreamConnector: Send + Sync + std::fmt::Debug {
    async fn connect(&self) -> Result<Box<dyn AsyncEngineStream>, EngineError>;
    fn endpoint_label(&self) -> String;
}

#[cfg(windows)]
pub use npipe::NamedPipeConnector;
pub use ssh::SshSocketConnector;
#[cfg(unix)]
pub use unix::UnixSocketConnector;
pub use wsl::WslRelayConnector;
