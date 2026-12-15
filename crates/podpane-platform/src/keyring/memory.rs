use std::collections::HashMap;
use std::sync::Mutex;

use zeroize::Zeroizing;

use crate::error::PlatformError;

use super::CredentialStore;

/// Session-only secret store for tests and minimal Linux setups without a keyring daemon.
#[derive(Debug, Default)]
pub struct InMemoryCredentialStore {
    secrets: Mutex<HashMap<String, Zeroizing<String>>>,
}

impl InMemoryCredentialStore {
    pub fn new() -> Self {
        Self::default()
    }
}

impl CredentialStore for InMemoryCredentialStore {
    fn get_secret(&self, account: &str) -> Result<Option<Zeroizing<String>>, PlatformError> {
        let guard = self
            .secrets
            .lock()
            .map_err(|_| PlatformError::Keyring("credential mutex poisoned".to_string()))?;
        Ok(guard.get(account).cloned())
    }

    fn set_secret(&self, account: &str, secret: &str) -> Result<(), PlatformError> {
        let mut guard = self
            .secrets
            .lock()
            .map_err(|_| PlatformError::Keyring("credential mutex poisoned".to_string()))?;
        guard.insert(account.to_string(), Zeroizing::new(secret.to_string()));
        Ok(())
    }

    fn delete_secret(&self, account: &str) -> Result<(), PlatformError> {
        let mut guard = self
            .secrets
            .lock()
            .map_err(|_| PlatformError::Keyring("credential mutex poisoned".to_string()))?;
        guard.remove(account);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::InMemoryCredentialStore;
    use crate::keyring::{CredentialStore, ssh_passphrase_account};

    #[test]
    fn stores_retrieves_and_deletes_session_secrets() {
        let store = InMemoryCredentialStore::new();
        let account = ssh_passphrase_account("prod-sgp-01");

        assert!(store.get_secret(&account).expect("read empty").is_none());
        store
            .set_secret(&account, "top-secret-passphrase")
            .expect("write secret");
        let loaded = store
            .get_secret(&account)
            .expect("read stored")
            .expect("secret present");
        assert_eq!(loaded.as_str(), "top-secret-passphrase");

        store.delete_secret(&account).expect("delete secret");
        assert!(store.get_secret(&account).expect("read deleted").is_none());
    }
}
