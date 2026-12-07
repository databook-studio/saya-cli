fn keyring_runtime() -> RuntimeConfig {
    runtime_from(
        "[ai]\nprovider = \"openai\"\nmodel = \"gpt-4o\"\napi_key = { keyring = \"openai\" }\n",
        "",
        BTreeMap::new(),
    )
}

fn keyring_credentials(store: saya_config::MemoryKeyStore) -> (TaskReadiness, TaskCheck) {
    let resolver =
        saya_config::MapSecretResolver::new([]).with_key_store(std::sync::Arc::new(store));
    let readiness = super::ai_readiness_with(&keyring_runtime(), &resolver);
    let credentials = check_named(&readiness, "credentials").clone();
    (readiness, credentials)
}

#[test]
fn a_stored_keyring_reference_is_reported_found_without_its_value() {
    use saya_config::KeyStore;
    const SENTINEL: &str = "sentinel-keyring-doctor-value";
    let store = saya_config::MemoryKeyStore::new();
    store.set("openai", SENTINEL).unwrap();
    let (readiness, credentials) = keyring_credentials(store);
    assert!(readiness.ready, "{readiness:?}");
    assert_eq!(credentials.status, CheckStatus::Ok);
    assert!(credentials.detail.contains("keyring:openai"), "{credentials:?}");
    assert!(credentials.detail.contains("found"), "{credentials:?}");
    let serialized = serde_json::to_string(&readiness).unwrap();
    assert!(!serialized.contains(SENTINEL), "{serialized}");
}

#[test]
fn a_missing_keyring_entry_fails_and_names_the_command_that_stores_it() {
    let (readiness, credentials) = keyring_credentials(saya_config::MemoryKeyStore::new());
    assert!(!readiness.ready);
    assert_eq!(credentials.status, CheckStatus::Fail);
    assert!(credentials.detail.contains("missing"), "{credentials:?}");
    let hint = credentials.hint.as_deref().unwrap_or_default();
    assert!(hint.contains("saya config key set openai"), "{credentials:?}");
}

#[test]
fn an_unavailable_store_fails_and_suggests_env_or_file() {
    let (readiness, credentials) = keyring_credentials(saya_config::MemoryKeyStore::unavailable());
    assert!(!readiness.ready);
    assert_eq!(credentials.status, CheckStatus::Fail);
    assert!(credentials.detail.contains("key store unavailable"), "{credentials:?}");
    let hint = credentials.hint.as_deref().unwrap_or_default();
    assert!(hint.contains("env") && hint.contains("file"), "{credentials:?}");
}
