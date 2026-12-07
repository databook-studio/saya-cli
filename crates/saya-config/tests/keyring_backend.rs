//! The platform adapter, driven over `keyring-core`'s mock backend so the real
//! OS store is never touched.

use std::sync::Arc;

use keyring_core::mock::Store;
use saya_config::{BackendKeyStore, KeyStore, KeyStoreError};

fn mock() -> BackendKeyStore {
    BackendKeyStore::new(Store::new().unwrap())
}

#[test]
fn set_get_delete_round_trip() {
    let store = mock();
    store.set("openai", "sk-backend-sentinel").unwrap();
    assert_eq!(store.get("openai").unwrap(), "sk-backend-sentinel");
    store.delete("openai").unwrap();
    assert_eq!(store.get("openai"), Err(KeyStoreError::Missing));
}

#[test]
fn unknown_name_is_missing() {
    assert_eq!(mock().get("nothing-here"), Err(KeyStoreError::Missing));
}

#[test]
fn deleting_an_absent_entry_is_missing() {
    assert_eq!(mock().delete("nothing-here"), Err(KeyStoreError::Missing));
}

#[test]
fn a_host_without_a_store_is_unavailable_for_every_call() {
    let store = BackendKeyStore::without_backend();
    assert_eq!(store.get("openai"), Err(KeyStoreError::Unavailable));
    assert_eq!(store.set("openai", "v"), Err(KeyStoreError::Unavailable));
    assert_eq!(store.delete("openai"), Err(KeyStoreError::Unavailable));
}

#[test]
fn invalid_names_never_reach_the_backend() {
    let store: Arc<dyn KeyStore> = Arc::new(mock());
    let error = store.set("bad\u{7}name", "v").unwrap_err();
    assert!(matches!(error, KeyStoreError::Failed(_)));
}
