use std::path::PathBuf;

use directories::ProjectDirs;

use crate::error::PlatformError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppPaths {
    pub config_dir: PathBuf,
    pub data_dir: PathBuf,
    pub logs_dir: PathBuf,
    pub cache_dir: PathBuf,
    pub themes_dir: PathBuf,
}

impl AppPaths {
    pub fn resolve() -> Result<Self, PlatformError> {
        let dirs =
            ProjectDirs::from("io", "podpane", "Podpane").ok_or(PlatformError::MissingAppDirs)?;
        let config_dir = dirs.config_dir().to_path_buf();
        let data_dir = dirs.data_local_dir().to_path_buf();
        let logs_dir = data_dir.join("logs");
        let cache_dir = dirs.cache_dir().to_path_buf();
        let themes_dir = config_dir.join("themes");

        Ok(Self {
            config_dir,
            data_dir,
            logs_dir,
            cache_dir,
            themes_dir,
        })
    }

    pub fn unread_crash_marker_path(&self) -> PathBuf {
        self.logs_dir.join(".last_crash_unread")
    }
}

#[cfg(test)]
mod tests {
    use super::AppPaths;

    #[test]
    fn resolves_all_application_directories() {
        let paths = AppPaths::resolve().expect("platform app dirs should resolve");
        assert!(paths.logs_dir.ends_with("logs"));
        assert!(paths.themes_dir.ends_with("themes"));
        assert!(
            paths
                .unread_crash_marker_path()
                .ends_with(".last_crash_marker_unread")
                || paths
                    .unread_crash_marker_path()
                    .ends_with(".last_crash_unread")
        );
    }
}
