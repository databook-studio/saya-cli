//! `{ keyring = "<name>" }` resolves through the injected key store. Every
//! test uses an in-memory store: nothing here touches the real OS keychain.

use std::sync::Arc;

use saya_config::{
    ConfigError, KeyStore, KeyStoreError, MapSecretResolver, MemoryKeyStore, SecretRef,
    SecretResolver,
};

const SENTINEL: &str = "sk-keyring-sentinel-7731";

fn keyring(name: &str) -> SecretRef {
    SecretRef::Keyring {
        keyring: name.into(),
    }
}

fn resolver(store: MemoryKeyStore) -> MapSecretResolver {
    MapSecretResolver::new([]).with_key_store(Arc::new(store))
}

fn error_of(resolver: &MapSecretResolver, reference: &SecretRef) -> ConfigError {
    match resolver.resolve(reference) {
        Ok(_) => panic!("the reference must not resolve"),
        Err(error) => error,
    }
}

#[test]
fn stored_key_resolves_to_its_value() {
    let store = MemoryKeyStore::new();
    store.set("openai", SENTINEL).unwrap();
    let resolved = resolver(store).resolve(&keyring("openai")).unwrap();
    assert_eq!(resolved.expose(), SENTINEL);
}

#[test]
fn missing_key_is_reported_by_label_without_a_fallback() {
    let error = error_of(&resolver(MemoryKeyStore::new()), &keyring("openai"));
    assert!(matches!(&error, ConfigError::MissingSecret(label) if label == "keyring:openai"));
}

#[test]
fn missing_key_does_not_fall_back_to_the_environment() {
    let resolver = MapSecretResolver::new([("openai".to_owned(), SENTINEL.to_owned())])
        .with_key_store(Arc::new(MemoryKeyStore::new()));
    let error = error_of(&resolver, &keyring("openai"));
    assert!(matches!(error, ConfigError::MissingSecret(_)));
}

#[test]
fn unavailable_store_is_a_typed_error_naming_the_alternatives() {
    let error = error_of(&resolver(MemoryKeyStore::unavailable()), &keyring("openai"));
    assert!(matches!(error, ConfigError::KeyringUnavailable));
    let text = error.to_string();
    assert!(text.contains("env") && text.contains("file"), "{text}");
}

#[test]
fn an_empty_stored_value_counts_as_missing() {
    let store = MemoryKeyStore::new();
    store.set("openai", "  \n").unwrap();
    let error = error_of(&resolver(store), &keyring("openai"));
    assert!(matches!(error, ConfigError::MissingSecret(_)));
}

#[test]
fn errors_and_labels_never_carry_the_key() {
    let store = MemoryKeyStore::new();
    store.set("openai", SENTINEL).unwrap();
    let resolver = resolver(store);
    let missing = error_of(&resolver, &keyring("other")).to_string();
    let unavailable = ConfigError::KeyringUnavailable.to_string();
    let failed = ConfigError::KeyringFailed("the OS key store failed").to_string();
    for text in [
        missing,
        unavailable,
        failed,
        keyring("openai").redacted_label(),
    ] {
        assert!(!text.contains(SENTINEL), "{text}");
    }
}

#[test]
fn invalid_names_are_refused_before_reaching_a_store() {
    let result = saya_config::validate_key_name("bad\nname");
    assert_eq!(
        result,
        Err(KeyStoreError::Failed("the key name is not valid"))
    );
    assert!(saya_config::validate_key_name("").is_err());
    assert!(saya_config::validate_key_name("openai-work").is_ok());
}

#[test]
fn new_names_are_limited_to_a_simple_class() {
    for good in ["openai", "work_key-2", "a.b", &"k".repeat(64)] {
        assert!(saya_config::validate_new_key_name(good).is_ok(), "{good}");
    }
    for bad in ["", "has space", "quo\"te", "new\nline", &"k".repeat(65)] {
        assert!(saya_config::validate_new_key_name(bad).is_err(), "{bad:?}");
    }
}
