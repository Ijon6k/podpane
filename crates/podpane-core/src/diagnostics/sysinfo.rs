use super::sanitizer::sanitize_text;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemInfoSnapshot {
    pub app_version: String,
    pub os: String,
    pub arch: String,
    pub renderer: String,
    pub active_runtime: Option<String>,
}

impl SystemInfoSnapshot {
    pub fn new(app_version: impl Into<String>, renderer: impl Into<String>) -> Self {
        Self {
            app_version: app_version.into(),
            os: std::env::consts::OS.to_string(),
            arch: std::env::consts::ARCH.to_string(),
            renderer: renderer.into(),
            active_runtime: None,
        }
    }

    pub fn with_active_runtime(mut self, runtime: impl Into<String>) -> Self {
        self.active_runtime = Some(runtime.into());
        self
    }

    pub fn format_sanitized(&self) -> String {
        let runtime = self.active_runtime.as_deref().unwrap_or("none");
        sanitize_text(&format!(
            "Podpane {}\nOS: {} ({})\nRenderer: {}\nActive Runtime: {}",
            self.app_version, self.os, self.arch, self.renderer, runtime
        ))
    }
}
