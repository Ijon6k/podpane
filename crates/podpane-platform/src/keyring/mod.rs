pub mod memory;
pub mod native;

use zeroize::Zeroizing;

use crate::error::PlatformError;

pub use memory::InMemoryCredentialStore;
pub use native::NativeKeyringStore;

pub const KEYRING_SERVICE: &str = "io.podpane.desktop";

pub trait CredentialStore: Send + Sync {
    fn get_secret(&self, account: &str) -> Result<Option<Zeroizing<String>>, PlatformError>;
    fn set_secret(&self, account: &str, secret: &str) -> Result<(), PlatformError>;
    fn delete_secret(&self, account: &str) -> Result<(), PlatformError>;
}

pub fn ssh_passphrase_account(host_id: &str) -> String {
    format!("ssh:{host_id}")
}

pub fn ssh_password_account(host_id: &str) -> String {
    format!("ssh-pw:{host_id}")
}

pub fn registry_token_account(registry: &str) -> String {
    format!("registry:{registry}")
}
