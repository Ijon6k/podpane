use std::backtrace::Backtrace;
use std::fs;
use std::panic::PanicHookInfo;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result};
use tracing_appender::non_blocking::WorkerGuard;
use tracing_subscriber::EnvFilter;

/// Initializes daily rolling file logging and installs the local panic hook.
pub fn init(logs_dir: &Path) -> Result<WorkerGuard> {
    fs::create_dir_all(logs_dir)
        .with_context(|| format!("failed to create logs directory {}", logs_dir.display()))?;

    let appender = tracing_appender::rolling::daily(logs_dir, "podpane.log");
    let (non_blocking, guard) = tracing_appender::non_blocking(appender);

    let env_filter =
        EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("podpane=info,warn"));

    let _ = tracing_subscriber::fmt()
        .with_env_filter(env_filter)
        .with_writer(non_blocking)
        .with_ansi(false)
        .try_init();

    install_panic_hook(logs_dir.to_path_buf());

    Ok(guard)
}

fn install_panic_hook(logs_dir: PathBuf) {
    let default_hook = std::panic::take_hook();

    std::panic::set_hook(Box::new(move |info| {
        let _ = write_crash_file(&logs_dir, info);
        default_hook(info);
    }));
}

fn write_crash_file(logs_dir: &Path, info: &PanicHookInfo<'_>) -> std::io::Result<()> {
    let epoch_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);

    let filename = format!("crash-{epoch_secs}.log");
    let crash_path = logs_dir.join(&filename);
    let payload = panic_payload(info);
    let location = info
        .location()
        .map(|loc| format!("{}:{}:{}", loc.file(), loc.line(), loc.column()))
        .unwrap_or_else(|| "unknown".to_string());
    let backtrace = Backtrace::force_capture();

    let body = format!(
        "podpane {} ({} {})\ntimestamp_unix: {}\nlocation: {}\npanic: {}\n\nbacktrace:\n{}",
        podpane_core::APP_VERSION,
        std::env::consts::OS,
        std::env::consts::ARCH,
        epoch_secs,
        location,
        payload,
        backtrace
    );

    fs::write(&crash_path, body)?;
    fs::write(logs_dir.join(".last_crash_unread"), filename)
}

fn panic_payload(info: &PanicHookInfo<'_>) -> String {
    if let Some(msg) = info.payload().downcast_ref::<&str>() {
        (*msg).to_string()
    } else if let Some(msg) = info.payload().downcast_ref::<String>() {
        msg.clone()
    } else {
        "non-string panic payload".to_string()
    }
}
