#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "windows")]
mod windows;

use std::path::Path;

use crate::error::PlatformError;

pub fn validate_external_url(url: &str) -> Result<(), PlatformError> {
    let trimmed = url.trim();
    if trimmed.is_empty() || trimmed.chars().any(char::is_control) {
        return Err(PlatformError::UnsafeUrl(url.to_string()));
    }

    let lower = trimmed.to_ascii_lowercase();
    let allowed = lower.starts_with("https://")
        || lower.starts_with("http://localhost:")
        || lower == "http://localhost"
        || lower.starts_with("http://localhost/")
        || lower.starts_with("http://127.0.0.1:")
        || lower == "http://127.0.0.1"
        || lower.starts_with("http://127.0.0.1/");

    if !allowed {
        return Err(PlatformError::UnsafeUrl(url.to_string()));
    }

    Ok(())
}

pub fn open_external_url(url: &str) -> Result<(), PlatformError> {
    validate_external_url(url)?;

    #[cfg(target_os = "windows")]
    {
        windows::open_external_url(url)
    }
    #[cfg(target_os = "macos")]
    {
        macos::open_external_url(url)
    }
    #[cfg(target_os = "linux")]
    {
        linux::open_external_url(url)
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        let _ = url;
        Err(PlatformError::UnsupportedOnOs)
    }
}

pub fn reveal_directory(path: &Path) -> Result<(), PlatformError> {
    if !path.exists() {
        return Err(PlatformError::Io(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "directory does not exist",
        )));
    }

    #[cfg(target_os = "windows")]
    {
        windows::reveal_directory(path)
    }
    #[cfg(target_os = "macos")]
    {
        macos::reveal_directory(path)
    }
    #[cfg(target_os = "linux")]
    {
        linux::reveal_directory(path)
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        let _ = path;
        Err(PlatformError::UnsupportedOnOs)
    }
}

#[cfg(test)]
mod tests {
    use super::validate_external_url;

    #[test]
    fn validates_allowed_urls_and_rejects_unsafe_schemes() {
        assert!(validate_external_url("https://github.com/podpane/podpane").is_ok());
        assert!(validate_external_url("http://localhost:8080/health").is_ok());
        assert!(validate_external_url("http://127.0.0.1:5432").is_ok());

        assert!(validate_external_url("file:///etc/passwd").is_err());
        assert!(validate_external_url("javascript:alert(1)").is_err());
        assert!(validate_external_url("http://example.com").is_err());
        assert!(validate_external_url("https://example.com\nfoo").is_err());
        assert!(validate_external_url("").is_err());
    }
}
