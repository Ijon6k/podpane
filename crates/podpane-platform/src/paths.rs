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

    pub fn settings_file_path(&self) -> PathBuf {
        self.config_dir.join("settings.json")
    }

    pub fn unread_crash_marker_path(&self) -> PathBuf {
        self.logs_dir.join(".last_crash_unread")
    }

    pub fn write_crash_report(
        &self,
        report: &podpane_core::diagnostics::CrashReport,
    ) -> Result<PathBuf, PlatformError> {
        std::fs::create_dir_all(&self.logs_dir)?;
        let file_name = format!("crash-{}.log", report.timestamp_unix);
        let log_path = self.logs_dir.join(&file_name);
        std::fs::write(&log_path, report.format_sanitized())?;
        std::fs::write(self.unread_crash_marker_path(), &file_name)?;
        Ok(log_path)
    }

    pub fn read_unread_crash(
        &self,
    ) -> Option<(String, PathBuf, podpane_core::diagnostics::CrashReport)> {
        let file_name = std::fs::read_to_string(self.unread_crash_marker_path())
            .ok()?
            .trim()
            .to_string();
        if file_name.is_empty()
            || file_name.contains('/')
            || file_name.contains('\\')
            || file_name.contains("..")
        {
            return None;
        }
        let log_path = self.logs_dir.join(&file_name);
        let raw = std::fs::read_to_string(&log_path).ok()?;
        let report = podpane_core::diagnostics::CrashReport::parse(&raw)?;
        Some((file_name, log_path, report))
    }

    pub fn clear_unread_crash(&self) -> Result<(), PlatformError> {
        let marker = self.unread_crash_marker_path();
        if marker.exists() {
            std::fs::remove_file(marker)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use podpane_core::diagnostics::CrashReport;

    use super::AppPaths;

    #[test]
    fn resolves_all_application_directories() {
        let paths = AppPaths::resolve().expect("platform app dirs should resolve");
        assert!(paths.logs_dir.ends_with("logs"));
        assert!(paths.themes_dir.ends_with("themes"));
        assert!(paths.settings_file_path().ends_with("settings.json"));
        assert!(
            paths
                .unread_crash_marker_path()
                .ends_with(".last_crash_marker_unread")
                || paths
                    .unread_crash_marker_path()
                    .ends_with(".last_crash_unread")
        );
    }

    #[test]
    fn writes_reads_and_clears_sanitized_crash_report() {
        let root = std::env::temp_dir().join(format!("podpane-crash-test-{}", std::process::id()));
        let paths = AppPaths {
            config_dir: root.join("config"),
            data_dir: root.join("data"),
            logs_dir: root.join("logs"),
            cache_dir: root.join("cache"),
            themes_dir: root.join("config").join("themes"),
        };

        let report = CrashReport::new(
            "0.1.0",
            1_765_812_345,
            "/home/dev/podpane/main.rs:99",
            "host 192.168.42.99 rejected DATABASE_PASSWORD=supersecret",
            "frame 0",
        );

        let log_path = paths
            .write_crash_report(&report)
            .expect("write crash report should succeed");
        let raw = std::fs::read_to_string(&log_path).expect("log file should exist");
        assert!(raw.contains("[REDACTED_IP]"));
        assert!(raw.contains("[REDACTED]"));
        assert!(!raw.contains("192.168.42.99"));
        assert!(!raw.contains("supersecret"));

        let (name, read_path, parsed) = paths
            .read_unread_crash()
            .expect("unread crash report should be readable");
        assert_eq!(name, "crash-1765812345.log");
        assert_eq!(read_path, log_path);
        assert_eq!(parsed, report);

        paths
            .clear_unread_crash()
            .expect("clear unread crash should succeed");
        assert!(paths.read_unread_crash().is_none());

        let _ = std::fs::remove_dir_all(&root);
    }
}
