//! The key command over an in-memory store: nothing here touches the real OS
//! key store.

use std::io::Cursor;

use saya_config::{KeyStore, MemoryKeyStore};

use super::{delete, set};

const SENTINEL: &str = "sk-key-command-sentinel-5521";

fn set_from(keys: &MemoryKeyStore, name: &str, stdin: &str) -> Result<String, String> {
    let mut input = Cursor::new(stdin.as_bytes().to_vec());
    let mut prompt = Vec::new();
    set(keys, name, &mut input, false, &mut prompt)
}

#[test]
fn set_reads_stdin_and_stores_the_key() {
    let keys = MemoryKeyStore::new();
    let message = set_from(&keys, "openai", &format!("{SENTINEL}\n")).unwrap();
    assert_eq!(keys.get("openai").unwrap(), SENTINEL);
    assert!(message.contains("keyring = \"openai\""), "{message}");
}

#[test]
fn set_never_echoes_the_key_in_its_message() {
    let keys = MemoryKeyStore::new();
    let message = set_from(&keys, "openai", &format!("{SENTINEL}\n")).unwrap();
    assert!(!message.contains(SENTINEL), "{message}");
}

#[test]
fn set_replaces_an_existing_entry() {
    let keys = MemoryKeyStore::new();
    keys.set("openai", "old").unwrap();
    set_from(&keys, "openai", &format!("{SENTINEL}\n")).unwrap();
    assert_eq!(keys.get("openai").unwrap(), SENTINEL);
}

#[test]
fn set_refuses_an_empty_key_and_stores_nothing() {
    let keys = MemoryKeyStore::new();
    let error = set_from(&keys, "openai", "\n").unwrap_err();
    assert!(error.contains("empty"), "{error}");
    assert!(keys.get("openai").is_err());
}

#[test]
fn set_refuses_a_bad_name_before_reading_stdin() {
    let keys = MemoryKeyStore::new();
    let error = set_from(&keys, "bad name", &format!("{SENTINEL}\n")).unwrap_err();
    assert!(error.contains("key name"), "{error}");
    assert!(!error.contains(SENTINEL), "{error}");
}

#[test]
fn set_on_a_host_without_a_store_names_the_alternatives_and_not_the_key() {
    let keys = MemoryKeyStore::unavailable();
    let error = set_from(&keys, "openai", &format!("{SENTINEL}\n")).unwrap_err();
    assert!(error.contains("env") && error.contains("file"), "{error}");
    assert!(!error.contains(SENTINEL), "{error}");
}

#[test]
fn delete_removes_the_entry() {
    let keys = MemoryKeyStore::new();
    keys.set("openai", SENTINEL).unwrap();
    let message = delete(&keys, "openai").unwrap();
    assert!(keys.get("openai").is_err());
    assert!(!message.contains(SENTINEL), "{message}");
}

#[test]
fn delete_of_an_absent_entry_says_so() {
    let error = delete(&MemoryKeyStore::new(), "openai").unwrap_err();
    assert!(error.contains("not found"), "{error}");
}

#[test]
fn delete_on_a_host_without_a_store_is_the_unavailable_error() {
    let error = delete(&MemoryKeyStore::unavailable(), "openai").unwrap_err();
    assert!(error.contains("no OS key store"), "{error}");
}

#[test]
fn config_key_set_and_delete_take_one_name() {
    use crate::cli::{Cli, Command, ConfigCommand, KeyCommand};
    use clap::Parser as _;
    let set = Cli::try_parse_from(["saya", "config", "key", "set", "openai"]).expect("set parses");
    assert!(matches!(
        set.command,
        Some(Command::Config {
            command: ConfigCommand::Key {
                command: KeyCommand::Set { ref name }
            }
        }) if name == "openai"
    ));
    let delete =
        Cli::try_parse_from(["saya", "config", "key", "delete", "openai"]).expect("delete parses");
    assert!(matches!(
        delete.command,
        Some(Command::Config {
            command: ConfigCommand::Key {
                command: KeyCommand::Delete { ref name }
            }
        }) if name == "openai"
    ));
    assert!(Cli::try_parse_from(["saya", "config", "key", "set"]).is_err());
    assert!(Cli::try_parse_from(["saya", "config", "key", "set", "a", "b"]).is_err());
}
