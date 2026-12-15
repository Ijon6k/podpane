use zeroize::Zeroizing;

use crate::error::PlatformError;

use super::{CredentialStore, KEYRING_SERVICE};

#[derive(Debug, Clone, Default)]
pub struct NativeKeyringStore {
    service: &'static str,
}

impl NativeKeyringStore {
    pub const fn new() -> Self {
        Self {
            service: KEYRING_SERVICE,
        }
    }
}

impl CredentialStore for NativeKeyringStore {
    fn get_secret(&self, account: &str) -> Result<Option<Zeroizing<String>>, PlatformError> {
        let entry = keyring::Entry::new(self.service, account)
            .map_err(|err| PlatformError::Keyring(err.to_string()))?;
        match entry.get_password() {
            Ok(secret) => Ok(Some(Zeroizing::new(secret))),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(err) => Err(PlatformError::Keyring(err.to_string())),
        }
    }

    fn set_secret(&self, account: &str, secret: &str) -> Result<(), PlatformError> {
        let entry = keyring::Entry::new(self.service, account)
            .map_err(|err| PlatformError::Keyring(err.to_string()))?;
        entry
            .set_password(secret)
            .map_err(|err| PlatformError::Keyring(err.to_string()))
    }

    fn delete_secret(&self, account: &str) -> Result<(), PlatformError> {
        let entry = keyring::Entry::new(self.service, account)
            .map_err(|err| PlatformError::Keyring(err.to_string()))?;
        match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(err) => Err(PlatformError::Keyring(err.to_string())),
        }
    }
}
