//! `saya config key set|delete <name>`: store or remove an API key in the OS
//! key store. The key is read from stdin without echo, written only to the
//! store, and never printed, logged, or put in an error.

use std::io::{BufRead, Write};

use saya_config::{ConfigError, KeyStore, KeyStoreError, validate_new_key_name};

use crate::secret_input::read_secret;

/// Stores the key read from `input` under `name`. `hidden` reads the terminal
/// with echo off; otherwise one bounded line comes from `input`. `prompt`
/// receives the question when `hidden`.
pub(crate) fn set(
    keys: &dyn KeyStore,
    name: &str,
    input: &mut dyn BufRead,
    hidden: bool,
    prompt: &mut dyn Write,
) -> Result<String, String> {
    validate_new_key_name(name).map_err(|error| store_message(error, name))?;
    if hidden {
        let _ = write!(prompt, "API key for \"{name}\" (input hidden): ");
        let _ = prompt.flush();
    }
    let read = read_secret(input, hidden);
    if hidden {
        let _ = writeln!(prompt);
    }
    let value = read.map_err(|error| error.to_string())?;
    keys.set(name, &value)
        .map_err(|error| store_message(error, name))?;
    Ok(format!(
        "Stored the key as keyring entry \"{name}\" in the OS key store. \
         Use it with api_key = {{ keyring = \"{name}\" }} under [ai]."
    ))
}

/// Removes the entry stored under `name`.
pub(crate) fn delete(keys: &dyn KeyStore, name: &str) -> Result<String, String> {
    validate_new_key_name(name).map_err(|error| store_message(error, name))?;
    keys.delete(name)
        .map_err(|error| store_message(error, name))?;
    Ok(format!(
        "Deleted keyring entry \"{name}\" from the OS key store."
    ))
}

/// Fixed phrases only: store text and key material never reach the message.
fn store_message(error: KeyStoreError, name: &str) -> String {
    match error {
        KeyStoreError::Missing => format!("keyring entry \"{name}\" was not found"),
        KeyStoreError::Unavailable => ConfigError::KeyringUnavailable.to_string(),
        KeyStoreError::Failed(reason) => {
            format!("key store error: {reason}")
        }
    }
}

#[cfg(test)]
#[path = "key_tests.rs"]
mod tests;
