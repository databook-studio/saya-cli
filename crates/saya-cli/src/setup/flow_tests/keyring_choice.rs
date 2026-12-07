// ------------------------------------------------ the OS keyring key choice ----

const KEYRING_SENTINEL: &str = "sk-setup-keyring-sentinel-9013";

/// Provider openai, default model, answer `keyring`, default entry name, type
/// the key, skip the database. The provider probe is skipped for a keyring
/// key, so only the write confirmation follows.
fn keyring_script(confirm: &str) -> String {
    format!("2\n\nkeyring\n\n{KEYRING_SENTINEL}\n7\n{confirm}\n")
}

fn keyring_flow(
    dir: &Path,
    script: &str,
    keys: &Arc<saya_config::MemoryKeyStore>,
) -> (i32, String) {
    let mut opts = options(dir);
    opts.keys = keys.clone();
    let mut input = Cursor::new(script.to_string());
    let mut output = Vec::new();
    let code = run_with(&mut opts, &mut input, &mut output).unwrap();
    (code, String::from_utf8(output).unwrap())
}

#[test]
fn choosing_the_keyring_writes_the_reference_not_the_key() {
    use saya_config::KeyStore;
    let dir = temp_dir("keyring-choice");
    let keys = Arc::new(saya_config::MemoryKeyStore::new());
    let (code, out) = keyring_flow(&dir, &keyring_script("y"), &keys);
    assert_eq!(code, 0, "{out}");
    let config = written_config(&dir, &out);
    assert!(
        config.contains("api_key = { keyring = \"openai\" }"),
        "{config}"
    );
    assert!(!config.contains(KEYRING_SENTINEL), "{config}");
    assert!(!out.contains(KEYRING_SENTINEL), "the key is never echoed: {out}");
    assert_eq!(keys.get("openai").unwrap(), KEYRING_SENTINEL);
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn declining_the_write_stores_nothing() {
    use saya_config::KeyStore;
    let dir = temp_dir("keyring-declined");
    let keys = Arc::new(saya_config::MemoryKeyStore::new());
    let (code, out) = keyring_flow(&dir, &keyring_script("n"), &keys);
    assert_eq!(code, 0, "{out}");
    assert!(keys.get("openai").is_err(), "nothing is stored before confirm");
    assert!(!dir.join("config.toml").exists());
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn an_unavailable_store_fails_with_the_alternatives_and_writes_nothing() {
    let dir = temp_dir("keyring-unavailable");
    let keys = Arc::new(saya_config::MemoryKeyStore::unavailable());
    let (code, out) = keyring_flow(&dir, &keyring_script("y"), &keys);
    assert_eq!(code, 2, "{out}");
    assert!(!dir.join("config.toml").exists(), "no half-written setup");
    assert!(!out.contains(KEYRING_SENTINEL), "{out}");
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn a_keyring_key_skips_the_provider_probe_and_says_why() {
    let dir = temp_dir("keyring-probe");
    let keys = Arc::new(saya_config::MemoryKeyStore::new());
    let (code, out) = keyring_flow(&dir, &keyring_script("n"), &keys);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("Provider probe skipped: the key is stored"), "{out}");
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn a_bad_entry_name_is_refused_and_reasked() {
    let dir = temp_dir("keyring-name");
    let keys = Arc::new(saya_config::MemoryKeyStore::new());
    let script = format!("2\n\nkeyring\nbad name\nwork-key\n{KEYRING_SENTINEL}\n7\ny\n");
    let (code, out) = keyring_flow(&dir, &script, &keys);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("use letters, digits"), "{out}");
    assert!(written_config(&dir, &out).contains("{ keyring = \"work-key\" }"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn an_empty_key_is_refused_three_times_then_the_section_cancels() {
    let dir = temp_dir("keyring-empty");
    let keys = Arc::new(saya_config::MemoryKeyStore::new());
    let (code, out) = keyring_flow(&dir, "2\n\nkeyring\n\n\n\n\n", &keys);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("No files were changed."), "{out}");
    assert!(!dir.join("config.toml").exists());
    let _ = fs::remove_dir_all(dir);
}
