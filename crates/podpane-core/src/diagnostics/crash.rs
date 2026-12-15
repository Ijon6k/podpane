use super::sanitizer::sanitize_text;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CrashReport {
    pub app_version: String,
    pub os: String,
    pub arch: String,
    pub timestamp_unix: u64,
    pub location: String,
    pub panic_summary: String,
    pub backtrace: String,
}

impl CrashReport {
    pub fn new(
        app_version: impl Into<String>,
        timestamp_unix: u64,
        location: impl Into<String>,
        panic_summary: impl Into<String>,
        backtrace: impl Into<String>,
    ) -> Self {
        Self {
            app_version: app_version.into(),
            os: std::env::consts::OS.to_string(),
            arch: std::env::consts::ARCH.to_string(),
            timestamp_unix,
            location: sanitize_text(&location.into()),
            panic_summary: sanitize_text(&panic_summary.into()),
            backtrace: sanitize_text(&backtrace.into()),
        }
    }

    pub fn format_sanitized(&self) -> String {
        format!(
            "podpane {} ({} {})\ntimestamp_unix: {}\nlocation: {}\npanic: {}\n\nbacktrace:\n{}",
            self.app_version,
            self.os,
            self.arch,
            self.timestamp_unix,
            sanitize_text(&self.location),
            sanitize_text(&self.panic_summary),
            sanitize_text(&self.backtrace),
        )
    }

    pub fn parse(raw: &str) -> Option<Self> {
        let mut lines = raw.lines();
        let header = lines.next()?;
        let rest = header.strip_prefix("podpane ")?;
        let (app_version, meta) = rest.split_once(" (")?;
        let (os, arch) = meta.strip_suffix(')')?.split_once(' ')?;

        let mut timestamp_unix = 0;
        let mut location = String::new();
        let mut panic_summary = String::new();
        let mut backtrace = String::new();
        let mut in_backtrace = false;

        for line in lines {
            if in_backtrace {
                if !backtrace.is_empty() {
                    backtrace.push('\n');
                }
                backtrace.push_str(line);
                continue;
            }
            if line == "backtrace:" {
                in_backtrace = true;
            } else if let Some(val) = line.strip_prefix("timestamp_unix: ") {
                timestamp_unix = val.trim().parse::<u64>().unwrap_or(0);
            } else if let Some(val) = line.strip_prefix("location: ") {
                location = val.to_string();
            } else if let Some(val) = line.strip_prefix("panic: ") {
                panic_summary = val.to_string();
            }
        }

        Some(Self {
            app_version: app_version.to_string(),
            os: os.to_string(),
            arch: arch.to_string(),
            timestamp_unix,
            location,
            panic_summary,
            backtrace,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::CrashReport;

    #[test]
    fn formats_and_parses_sanitized_crash_report() {
        let report = CrashReport::new(
            "0.1.0",
            1_765_800_000,
            "/Users/alice/podpane/src/main.rs:42",
            "ssh error connecting to 10.0.0.5 DB_PASSWORD=secret",
            "frame 0",
        );

        let text = report.format_sanitized();
        assert!(!text.contains("alice"));
        assert!(!text.contains("10.0.0.5"));
        assert!(!text.contains("secret"));

        let parsed = CrashReport::parse(&text).expect("round-trip crash report");
        assert_eq!(parsed, report);
    }
}
