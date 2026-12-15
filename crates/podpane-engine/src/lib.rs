#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

use thiserror::Error;

#[derive(Debug, Error)]
pub enum EngineError {
    #[error("operation blocked while host {host_alias} is in safe mode")]
    WriteLocked { host_alias: String },

    #[error("engine transport error: {0}")]
    Transport(String),
}
