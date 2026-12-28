//! Ready-made [`SecretStore`]s.

use std::collections::HashMap;
use std::sync::Mutex;

use crate::api::{Result, Secret, SecretStore};

/// Keeps secrets in memory only. For tests, and for apps with their own persistence.
#[derive(Default)]
pub struct MemorySecrets(Mutex<HashMap<String, Secret>>);

impl SecretStore for MemorySecrets {
    fn get(&self, key: &str) -> Result<Option<Secret>> {
        let map = self.0.lock().unwrap_or_else(|e| e.into_inner());
        Ok(map.get(key).map(|s| Secret::new(s.expose().to_owned())))
    }

    fn set(&self, key: &str, secret: &Secret) -> Result<()> {
        let mut map = self.0.lock().unwrap_or_else(|e| e.into_inner());
        map.insert(key.to_owned(), Secret::new(secret.expose().to_owned()));
        Ok(())
    }

    fn delete(&self, key: &str) -> Result<()> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).remove(key);
        Ok(())
    }
}

/// The system keychain.
#[cfg(all(feature = "keychain", not(target_os = "android")))]
#[derive(Default)]
pub struct KeychainSecrets;

#[cfg(all(feature = "keychain", not(target_os = "android")))]
mod keychain {
    use super::*;
    use crate::api::Error;

    fn entry(key: &str) -> Result<keyring::Entry> {
        keyring::Entry::new("beMAIL", key).map_err(|e| Error::Secrets(e.to_string()))
    }

    impl SecretStore for KeychainSecrets {
        fn get(&self, key: &str) -> Result<Option<Secret>> {
            match entry(key)?.get_password() {
                Ok(p) => Ok(Some(Secret::new(p))),
                Err(keyring::Error::NoEntry) => Ok(None),
                Err(e) => Err(Error::Secrets(e.to_string())),
            }
        }

        fn set(&self, key: &str, secret: &Secret) -> Result<()> {
            entry(key)?
                .set_password(secret.expose())
                .map_err(|e| Error::Secrets(e.to_string()))
        }

        fn delete(&self, key: &str) -> Result<()> {
            match entry(key)?.delete_credential() {
                Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
                Err(e) => Err(Error::Secrets(e.to_string())),
            }
        }
    }
}
