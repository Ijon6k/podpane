use podpane_core::model::DiagnosticError;
use podpane_core::safety::SafetyError;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum EngineError {
    #[error("safe mode blocks '{operation}' while host '{host_alias}' is read-only")]
    WriteLocked {
        host_alias: String,
        operation: &'static str,
    },

    #[error("engine transport error: {0}")]
    Transport(String),

    #[error("engine HTTP error ({status}): {message}")]
    Http { status: u16, message: String },

    #[error("SSH protocol error: {0}")]
    Ssh(String),

    #[error("unknown SSH host key for {host}:{port} ({algorithm} {fingerprint})")]
    HostKeyUnknown {
        host: String,
        port: u16,
        algorithm: String,
        fingerprint: String,
        key_blob_base64: String,
    },

    #[error(
        "SSH host key mismatch for {host}:{port} at line {line}: expected {expected_fingerprint}, got {actual_fingerprint}"
    )]
    HostKeyMismatch {
        host: String,
        port: u16,
        expected_fingerprint: String,
        actual_fingerprint: String,
        line: usize,
    },

    #[error("SSH authentication failed: {0}")]
    AuthFailed(String),

    #[error("JSON decode error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("invalid engine input: {0}")]
    InvalidInput(String),

    #[error("{0:?}")]
    Diagnostic(Box<DiagnosticError>),
}

impl From<SafetyError> for EngineError {
    fn from(err: SafetyError) -> Self {
        match err {
            SafetyError::WriteLocked {
                host_alias,
                operation,
            } => Self::WriteLocked {
                host_alias,
                operation,
            },
        }
    }
}

impl From<DiagnosticError> for EngineError {
    fn from(err: DiagnosticError) -> Self {
        Self::Diagnostic(Box::new(err))
    }
}
