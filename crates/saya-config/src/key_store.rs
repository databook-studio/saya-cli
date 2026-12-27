//! The OS key store seam. `{ keyring = "<name>" }` references resolve through
//! a [`KeyStore`]; production uses the platform store (macOS Keychain,
//! Windows Credential Manager, Linux kernel keyutils), tests inject
//! [`MemoryKeyStore`] so nothing ever touches the real OS store.
//!
//! The service name is fixed ([`KEYRING_SERVICE`]); the account is the
//! reference name. Errors carry no key material and no store-supplied text.

use std::{collections::BTreeMap, sync::Mutex, time::Duration};

mod bounded;
mod os;
mod turn;

pub use os::{BackendKeyStore, os_key_store};
pub use turn::Turn;

/// Every Saya entry lives under this service name; the account is the
/// reference name from the config.
pub const KEYRING_SERVICE: &str = "saya";

/// The longest reference name accepted, in bytes. Bounds what reaches a store.
pub const KEY_NAME_MAX: usize = 128;

/// Why a store request did not return or change a key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyStoreError {
    /// The store is reachable and holds no entry under that name.
    Missing,
    /// No usable store here (headless host, no service, unsupported platform).
    Unavailable,
    /// The store answered but refused or failed; the reason is a fixed phrase.
    Failed(&'static str),
}

/// Reads and writes named secrets in an OS credential store.
pub trait KeyStore: Send + Sync {
    fn get(&self, name: &str) -> Result<String, KeyStoreError>;
    fn set(&self, name: &str, value: &str) -> Result<(), KeyStoreError>;
    fn delete(&self, name: &str) -> Result<(), KeyStoreError>;

    /// Waits at most `wait` until nobody else, here or in another process, is
    /// in the middle of several steps on this store, and keeps them out until
    /// the turn is dropped. The calls above do not wait for it.
    fn turn(&self, wait: Duration) -> Result<Turn, KeyStoreError>;
}

/// A reference name is a bounded, non-empty, printable identifier: it becomes
/// the store's account string, so control characters are refused.
pub fn validate_key_name(name: &str) -> Result<(), KeyStoreError> {
    if name.is_empty() || name.len() > KEY_NAME_MAX || name.chars().any(char::is_control) {
        return Err(KeyStoreError::Failed("the key name is not valid"));
    }
    Ok(())
}

/// The stricter rule for names Saya itself creates (`saya config key set`,
/// `saya setup`): `[A-Za-z0-9_.-]{1,64}`, so the name can be written into
/// `config.toml` without escaping.
pub fn validate_new_key_name(name: &str) -> Result<(), KeyStoreError> {
    let simple = !name.is_empty()
        && name.len() <= 64
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-'));
    if simple {
        Ok(())
    } else {
        Err(KeyStoreError::Failed(
            "a key name uses letters, digits, '_', '.' or '-' (1 to 64 characters)",
        ))
    }
}

/// An in-process store for tests and injected seams. `unavailable()` models a
/// host with no store.
#[derive(Default)]
pub struct MemoryKeyStore {
    entries: Mutex<BTreeMap<String, String>>,
    turns: turn::Turns,
    unavailable: bool,
}

impl MemoryKeyStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn unavailable() -> Self {
        Self {
            unavailable: true,
            ..Self::default()
        }
    }

    fn entries(&self) -> std::sync::MutexGuard<'_, BTreeMap<String, String>> {
        self.entries.lock().unwrap_or_else(|p| p.into_inner())
    }
}

impl KeyStore for MemoryKeyStore {
    fn get(&self, name: &str) -> Result<String, KeyStoreError> {
        if self.unavailable {
            return Err(KeyStoreError::Unavailable);
        }
        self.entries()
            .get(name)
            .cloned()
            .ok_or(KeyStoreError::Missing)
    }

    fn set(&self, name: &str, value: &str) -> Result<(), KeyStoreError> {
        if self.unavailable {
            return Err(KeyStoreError::Unavailable);
        }
        self.entries().insert(name.to_owned(), value.to_owned());
        Ok(())
    }

    fn delete(&self, name: &str) -> Result<(), KeyStoreError> {
        if self.unavailable {
            return Err(KeyStoreError::Unavailable);
        }
        self.entries()
            .remove(name)
            .map(|_| ())
            .ok_or(KeyStoreError::Missing)
    }

    fn turn(&self, wait: Duration) -> Result<Turn, KeyStoreError> {
        self.turns.take(wait)
    }
}
