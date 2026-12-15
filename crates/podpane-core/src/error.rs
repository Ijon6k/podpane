use thiserror::Error;

use crate::safety::SafetyError;

#[derive(Debug, Error)]
pub enum CoreError {
    #[error("invalid configuration: {0}")]
    InvalidConfig(String),

    #[error("invalid theme definition: {0}")]
    InvalidTheme(String),

    #[error(transparent)]
    Safety(#[from] SafetyError),

    #[error("failed to parse CLI command: {0}")]
    CliParse(String),
}
