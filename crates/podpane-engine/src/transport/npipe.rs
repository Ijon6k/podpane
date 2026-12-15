use std::time::Duration;

use async_trait::async_trait;
use tokio::net::windows::named_pipe::ClientOptions;

use crate::error::EngineError;
use crate::transport::{AsyncEngineStream, StreamConnector};

const ERROR_PIPE_BUSY: i32 = 231;

#[derive(Debug, Clone)]
pub struct NamedPipeConnector {
    pipe_name: String,
}

impl NamedPipeConnector {
    pub fn new(pipe_name: impl Into<String>) -> Self {
        Self {
            pipe_name: pipe_name.into(),
        }
    }

    pub fn pipe_name(&self) -> &str {
        &self.pipe_name
    }
}

#[async_trait]
impl StreamConnector for NamedPipeConnector {
    async fn connect(&self) -> Result<Box<dyn AsyncEngineStream>, EngineError> {
        let mut attempts = 0_u8;
        loop {
            match ClientOptions::new().open(&self.pipe_name) {
                Ok(client) => return Ok(Box::new(client)),
                Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY) && attempts < 5 => {
                    attempts = attempts.saturating_add(1);
                    tokio::time::sleep(Duration::from_millis(40)).await;
                }
                Err(e) => {
                    return Err(EngineError::Transport(format!("{}: {e}", self.pipe_name)));
                }
            }
        }
    }

    fn endpoint_label(&self) -> String {
        self.pipe_name.clone()
    }
}
