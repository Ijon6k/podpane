use crate::error::PlatformError;

/// POSIX single-quote escaping safe for remote `/bin/sh` execution.
pub fn shell_escape(arg: &str) -> String {
    let escaped = arg.replace('\'', "'\\''");
    format!("'{escaped}'")
}

/// Validates safe resource identifiers (systemd units, container names, branches) before shell use.
pub fn validate_identifier(id: &str) -> Result<(), PlatformError> {
    if id.is_empty() || id.starts_with('-') || id.contains("..") {
        return Err(PlatformError::InvalidIdentifier(id.to_string()));
    }
    let valid = id
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b'@' | b':' | b'/'));
    if !valid {
        return Err(PlatformError::InvalidIdentifier(id.to_string()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{shell_escape, validate_identifier};

    #[test]
    fn escapes_hostile_shell_inputs() {
        assert_eq!(shell_escape("foo; rm -rf /"), "'foo; rm -rf /'");
        assert_eq!(shell_escape("a'b"), "'a'\\''b'");
        assert_eq!(shell_escape("$(whoami)"), "'$(whoami)'");
    }

    #[test]
    fn rejects_dangerous_identifiers() {
        assert!(validate_identifier("pricelyt-api.service").is_ok());
        assert!(validate_identifier("user@host:22").is_ok());
        assert!(validate_identifier("").is_err());
        assert!(validate_identifier("-rf").is_err());
        assert!(validate_identifier("../etc/passwd").is_err());
        assert!(validate_identifier("foo;id").is_err());
        assert!(validate_identifier("foo$(bar)").is_err());
    }
}
