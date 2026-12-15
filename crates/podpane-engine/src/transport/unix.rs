use std::path::PathBuf;

use async_trait::async_trait;
use tokio::net::UnixStream;

use crate::error::EngineError;
use crate::transport::{AsyncEngineStream, StreamConnector};

#[derive(Debug, Clone)]
pub struct UnixSocketConnector {
    path: PathBuf,
}

impl UnixSocketConnector {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    pub fn path(&self) -> &std::path::Path {
        &self.path
    }
}

#[async_trait]
impl StreamConnector for UnixSocketConnector {
    async fn connect(&self) -> Result<Box<dyn AsyncEngineStream>, EngineError> {
        let stream = UnixStream::connect(&self.path)
            .await
            .map_err(|e| EngineError::Transport(format!("{}: {e}", self.path.display())))?;
        Ok(Box::new(stream))
    }

    fn endpoint_label(&self) -> String {
        self.path.display().to_string()
    }
}
