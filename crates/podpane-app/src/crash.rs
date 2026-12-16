use std::backtrace::Backtrace;
use std::time::{SystemTime, UNIX_EPOCH};

use podpane_core::diagnostics::CrashReport;
use podpane_platform::AppPaths;

pub fn install_panic_hook(paths: AppPaths) {
    let previous_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let timestamp_unix = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());

        let location = info
            .location()
            .map_or_else(|| "unknown".to_string(), ToString::to_string);

        let payload = if let Some(s) = info.payload().downcast_ref::<&str>() {
            (*s).to_string()
        } else if let Some(s) = info.payload().downcast_ref::<String>() {
            s.clone()
        } else {
            "non-string panic payload".to_string()
        };

        let backtrace = Backtrace::force_capture().to_string();
        let report = CrashReport::new(
            podpane_core::APP_VERSION,
            timestamp_unix,
            location,
            payload,
            backtrace,
        );
        let _ = paths.write_crash_report(&report);
        previous_hook(info);
    }));
}
