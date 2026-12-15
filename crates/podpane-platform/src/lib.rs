#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

use std::path::PathBuf;

use directories::ProjectDirs;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum PlatformError {
    #[error("unable to determine application directories")]
    MissingAppDirs,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppPaths {
    pub config_dir: PathBuf,
    pub data_dir: PathBuf,
    pub logs_dir: PathBuf,
}

impl AppPaths {
    /// Resolves OS-appropriate config, data, and log directories.
    pub fn resolve() -> Result<Self, PlatformError> {
        let dirs =
            ProjectDirs::from("io", "podpane", "Podpane").ok_or(PlatformError::MissingAppDirs)?;
        let config_dir = dirs.config_dir().to_path_buf();
        let data_dir = dirs.data_local_dir().to_path_buf();
        let logs_dir = data_dir.join("logs");

        Ok(Self {
            config_dir,
            data_dir,
            logs_dir,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::AppPaths;

    #[test]
    fn resolves_non_empty_paths() {
        let paths = AppPaths::resolve().expect("platform app dirs should resolve");
        assert!(paths.logs_dir.ends_with("logs"));
        assert_ne!(paths.config_dir.as_os_str(), "");
        assert_ne!(paths.data_dir.as_os_str(), "");
    }
}
