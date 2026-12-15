#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

pub mod discovery;
pub mod error;
pub mod keyring;
pub mod launcher;
pub mod paths;
pub mod ssh;
pub mod wsl;

pub use error::PlatformError;
pub use paths::AppPaths;
