use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::Read,
    sync::Arc,
};

use saya_types::SecretRef;

use crate::{ConfigError, KeyStore, KeyStoreError, os_key_store};

const SECRET_FILE_BYTE_LIMIT: usize = 1024 * 1024;

/// Opaque resolved secret. It deliberately implements neither `Debug` nor `Serialize`.
pub struct ResolvedSecret(String);

impl ResolvedSecret {
    pub fn expose(&self) -> &str {
        &self.0
    }
}

pub trait SecretResolver: Send + Sync {
    fn resolve(&self, reference: &SecretRef) -> Result<ResolvedSecret, ConfigError>;

    /// The store `{ keyring = ... }` references resolve through, for callers
    /// that must also *write* one (an MCP sign-in keeps its tokens there). A
    /// resolver with an injected store returns that store, so a test never
    /// reaches the real OS one.
    fn key_store(&self) -> Arc<dyn KeyStore> {
        os_key_store()
    }
}

/// Runtime-independent resolver seam used by tests and later CLI environment wiring.
#[derive(Clone)]
pub struct MapSecretResolver {
    values: BTreeMap<String, String>,
    keys: Arc<dyn KeyStore>,
}

impl MapSecretResolver {
    pub fn new(values: impl IntoIterator<Item = (String, String)>) -> Self {
        Self {
            values: values.into_iter().collect(),
            keys: os_key_store(),
        }
    }

    /// Resolves `{ keyring = ... }` references through `keys` instead of the
    /// OS store; tests inject an in-memory store here.
    #[must_use]
    pub fn with_key_store(mut self, keys: Arc<dyn KeyStore>) -> Self {
        self.keys = keys;
        self
    }
}

impl SecretResolver for MapSecretResolver {
    fn key_store(&self) -> Arc<dyn KeyStore> {
        Arc::clone(&self.keys)
    }

    fn resolve(&self, reference: &SecretRef) -> Result<ResolvedSecret, ConfigError> {
        match reference {
            SecretRef::Env { env } => self
                .values
                .get(env)
                .cloned()
                .map(ResolvedSecret)
                .ok_or_else(|| ConfigError::MissingSecret(reference.redacted_label())),
            SecretRef::File { file } => resolve_file_secret(file),
            SecretRef::Keyring { keyring } => resolve_keyring_secret(&*self.keys, keyring),
        }
    }
}

/// The key comes from the OS store only. A missing entry or an empty value is
/// a missing secret; an absent store is its own error — never a fallback.
fn resolve_keyring_secret(keys: &dyn KeyStore, name: &str) -> Result<ResolvedSecret, ConfigError> {
    let label = || {
        SecretRef::Keyring {
            keyring: name.into(),
        }
        .redacted_label()
    };
    match keys.get(name) {
        Ok(value) if value.trim().is_empty() => Err(ConfigError::MissingSecret(label())),
        Ok(value) => Ok(ResolvedSecret(value.trim_end().into())),
        Err(KeyStoreError::Missing) => Err(ConfigError::MissingSecret(label())),
        Err(KeyStoreError::Unavailable) => Err(ConfigError::KeyringUnavailable),
        Err(KeyStoreError::Failed(reason)) => Err(ConfigError::KeyringFailed(reason)),
    }
}

fn resolve_file_secret(path: &str) -> Result<ResolvedSecret, ConfigError> {
    let metadata = fs::symlink_metadata(path)
        .map_err(|_| ConfigError::SecretFile("[redacted path]".into()))?;
    if !metadata.file_type().is_file() {
        return Err(ConfigError::SecretFile("[redacted path]".into()));
    }

    let file = File::open(path).map_err(|_| ConfigError::SecretFile("[redacted path]".into()))?;
    if !file
        .metadata()
        .map_err(|_| ConfigError::SecretFile("[redacted path]".into()))?
        .file_type()
        .is_file()
    {
        return Err(ConfigError::SecretFile("[redacted path]".into()));
    }

    let mut bytes = Vec::new();
    file.take((SECRET_FILE_BYTE_LIMIT + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|_| ConfigError::SecretFile("[redacted path]".into()))?;
    if bytes.len() > SECRET_FILE_BYTE_LIMIT {
        return Err(ConfigError::SecretFile("[redacted path]".into()));
    }
    let value =
        String::from_utf8(bytes).map_err(|_| ConfigError::SecretFile("[redacted path]".into()))?;
    Ok(ResolvedSecret(value.trim_end().into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_path(name: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!(
            "saya-config-secret-{name}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ))
    }

    #[test]
    fn file_secret_is_trimmed() {
        let path = temp_path("trim");
        fs::write(&path, "secret-value\n\n").unwrap();
        let resolver = MapSecretResolver::new([]);
        let resolved = resolver
            .resolve(&SecretRef::File {
                file: path.to_string_lossy().into_owned(),
            })
            .unwrap();
        assert_eq!(resolved.expose(), "secret-value");
        let _ = fs::remove_file(path);
    }

    #[test]
    fn oversized_file_secret_is_rejected_without_payload() {
        let path = temp_path("oversized");
        let sentinel = "secret-file-sentinel";
        let mut bytes = vec![b'x'; SECRET_FILE_BYTE_LIMIT + 1];
        bytes[..sentinel.len()].copy_from_slice(sentinel.as_bytes());
        fs::write(&path, bytes).unwrap();
        let resolver = MapSecretResolver::new([]);
        let error = match resolver.resolve(&SecretRef::File {
            file: path.to_string_lossy().into_owned(),
        }) {
            Ok(_) => panic!("oversized secret files must be rejected"),
            Err(error) => error,
        };
        let rendered = error.to_string();
        assert!(!rendered.contains(sentinel));
        let _ = fs::remove_file(path);
    }

    #[test]
    fn nonregular_file_secret_is_rejected() {
        let path = temp_path("directory");
        fs::create_dir(&path).unwrap();
        let resolver = MapSecretResolver::new([]);
        let error = match resolver.resolve(&SecretRef::File {
            file: path.to_string_lossy().into_owned(),
        }) {
            Ok(_) => panic!("directories are not secret files"),
            Err(error) => error,
        };
        assert!(matches!(error, ConfigError::SecretFile(_)));
        let _ = fs::remove_dir(path);
    }
}
