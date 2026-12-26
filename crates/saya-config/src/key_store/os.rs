//! The platform adapter over `keyring-core`. Each platform links one pure-Rust
//! store, so no system C library is needed at build time and the static musl
//! builds still link: macOS Keychain, Windows Credential Manager, and the
//! Linux kernel keyutils store. Anywhere else there is no store and every
//! call reports [`KeyStoreError::Unavailable`].

use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use keyring_core::{CredentialStore, Entry, Error};

use super::bounded::{READ_LIMIT, within};
use super::turn::{Turn, Turns, os_file};
use super::{KEYRING_SERVICE, KeyStore, KeyStoreError, validate_key_name};

/// A [`KeyStore`] over any `keyring-core` credential store. `backend: None`
/// is a host with no store.
pub struct BackendKeyStore {
    backend: Option<Arc<CredentialStore>>,
    turns: Turns,
}

impl BackendKeyStore {
    pub fn new(backend: Arc<CredentialStore>) -> Self {
        Self {
            backend: Some(backend),
            turns: Turns::default(),
        }
    }

    /// Takes turns with every other store that names `file`.
    fn taking_turns(mut self, file: Option<PathBuf>) -> Self {
        self.turns = Turns::among(file);
        self
    }

    pub fn without_backend() -> Self {
        Self {
            backend: None,
            turns: Turns::default(),
        }
    }

    fn entry(&self, name: &str) -> Result<Entry, KeyStoreError> {
        validate_key_name(name)?;
        let backend = self.backend.as_ref().ok_or(KeyStoreError::Unavailable)?;
        backend
            .build(KEYRING_SERVICE, name, None)
            .map_err(map_error)
    }
}

impl KeyStore for BackendKeyStore {
    fn get(&self, name: &str) -> Result<String, KeyStoreError> {
        let entry = self.entry(name)?;
        within(READ_LIMIT, move || entry.get_password().map_err(map_error))
    }

    fn set(&self, name: &str, value: &str) -> Result<(), KeyStoreError> {
        self.entry(name)?.set_password(value).map_err(map_error)
    }

    fn delete(&self, name: &str) -> Result<(), KeyStoreError> {
        self.entry(name)?.delete_credential().map_err(map_error)
    }

    fn turn(&self, wait: Duration) -> Result<Turn, KeyStoreError> {
        self.turns.take(wait)
    }
}

/// Store text is never forwarded: it could name an account or a path.
fn map_error(error: Error) -> KeyStoreError {
    match error {
        Error::NoEntry => KeyStoreError::Missing,
        Error::NoStorageAccess(_) | Error::NoDefaultStore | Error::NotSupportedByStore(_) => {
            KeyStoreError::Unavailable
        }
        Error::PlatformFailure(_) => KeyStoreError::Failed("the OS key store reported a failure"),
        Error::BadEncoding(_) | Error::BadDataFormat(..) | Error::BadStoreFormat(_) => {
            KeyStoreError::Failed("the stored entry is not a text secret")
        }
        Error::TooLong(..) | Error::Invalid(..) => {
            KeyStoreError::Failed("the OS key store rejected the key name or value")
        }
        Error::Ambiguous(_) => KeyStoreError::Failed("more than one entry matches the name"),
        _ => KeyStoreError::Failed("the OS key store failed"),
    }
}

#[cfg(target_os = "macos")]
fn platform_backend() -> Result<Arc<CredentialStore>, Error> {
    let store: Arc<CredentialStore> = apple_native_keyring_store::keychain::Store::new()?;
    Ok(store)
}

#[cfg(target_os = "windows")]
fn platform_backend() -> Result<Arc<CredentialStore>, Error> {
    let store: Arc<CredentialStore> = windows_native_keyring_store::Store::new()?;
    Ok(store)
}

#[cfg(target_os = "linux")]
fn platform_backend() -> Result<Arc<CredentialStore>, Error> {
    let store: Arc<CredentialStore> = linux_keyutils_keyring_store::Store::new()?;
    Ok(store)
}

#[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
fn platform_backend() -> Result<Arc<CredentialStore>, Error> {
    Err(Error::NoDefaultStore)
}

/// The process-wide platform store, created on first use. A host where the
/// store cannot be created gets a store that reports `Unavailable`.
pub fn os_key_store() -> Arc<dyn KeyStore> {
    static STORE: OnceLock<Arc<BackendKeyStore>> = OnceLock::new();
    let store = STORE.get_or_init(|| {
        Arc::new(match platform_backend() {
            Ok(backend) => BackendKeyStore::new(backend).taking_turns(os_file()),
            Err(_) => BackendKeyStore::without_backend(),
        })
    });
    Arc::clone(store) as Arc<dyn KeyStore>
}
