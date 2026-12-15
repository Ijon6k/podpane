use thiserror::Error;

#[derive(Debug, Error)]
pub enum PlatformError {
    #[error("unable to determine application directories")]
    MissingAppDirs,

    #[error("operation is unsupported on this operating system")]
    UnsupportedOnOs,

    #[error("invalid identifier '{0}'")]
    InvalidIdentifier(String),

    #[error("rejected unsafe URL '{0}'")]
    UnsafeUrl(String),

    #[error("platform I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("keyring error: {0}")]
    Keyring(String),

    #[error("WSL error: {0}")]
    Wsl(String),
}
