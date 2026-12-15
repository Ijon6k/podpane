use std::fs::{self, Permissions};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

pub fn set_owner_only_mode(path: &Path) -> std::io::Result<()> {
    fs::set_permissions(path, Permissions::from_mode(0o600))
}

pub fn check_private_key_mode(path: &Path) -> Option<String> {
    let meta = fs::metadata(path).ok()?;
    let mode = meta.permissions().mode() & 0o777;
    if mode & 0o077 != 0 {
        return Some(format!(
            "Private key '{}' permissions ({mode:03o}) are too open; run: chmod 600 {}",
            path.display(),
            path.display()
        ));
    }
    None
}
