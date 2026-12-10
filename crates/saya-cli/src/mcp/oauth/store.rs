//! Where a sign-in lives: the OS key store, under three entries per server.
//!
//! Tokens never go to config, a session, a log, or history. They are split
//! across entries — the access token, the refresh token, and a small record of
//! which server and client they belong to — because a platform store may bound
//! one entry's size (Windows Credential Manager does), and a signed access token
//! can be large. The record is written last and read first, so a half-written
//! sign-in reads as no sign-in rather than as a mismatched pair.
//!
//! The record binds the tokens to the exact URL they were issued for. A
//! configuration whose `url` later changes does not inherit them: the access
//! token goes to the origin it was granted for and to no other.

use std::sync::Arc;

use saya_config::{KeyStore, KeyStoreError};
use serde::{Deserialize, Serialize};

use super::AuthError;

/// How the client proves itself at the token endpoint (RFC 6749 2.3.1,
/// RFC 7591). A record from before this was stored states none and keeps the
/// RFC's default, HTTP Basic.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum TokenAuth {
    /// `client_secret_basic`: the secret in the `Authorization` header.
    #[default]
    Basic,
    /// `client_secret_post`: the secret in the request body.
    Post,
    /// `none`: a public client sends no secret.
    None,
}

/// What a login learned and a refresh needs again.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Registration {
    /// The server URL the tokens were issued for.
    pub(crate) resource: String,
    pub(crate) client_id: String,
    pub(crate) token_endpoint: String,
    #[serde(default)]
    pub(crate) token_auth: TokenAuth,
}

/// The tokens themselves. `Debug` is not derived: a token must not reach a log
/// by a stray `{:?}`.
#[derive(Clone, PartialEq)]
pub(crate) struct TokenSet {
    pub(crate) access_token: String,
    pub(crate) refresh_token: Option<String>,
    /// Seconds since the Unix epoch, when the server said the access token ends.
    pub(crate) expires_at: Option<u64>,
}

#[derive(Serialize, Deserialize)]
struct Record {
    #[serde(flatten)]
    registration: Registration,
    expires_at: Option<u64>,
}

/// One server's entries in a [`KeyStore`].
pub(crate) struct TokenStore {
    keys: Arc<dyn KeyStore>,
    server: String,
}

impl TokenStore {
    pub(crate) fn new(keys: Arc<dyn KeyStore>, server: &str) -> Self {
        Self {
            keys,
            server: server.to_owned(),
        }
    }

    fn name(&self, part: &str) -> String {
        format!("mcp-oauth:{}:{part}", self.server)
    }

    /// Saves a sign-in. The record goes last.
    pub(crate) fn save(
        &self,
        registration: &Registration,
        tokens: &TokenSet,
    ) -> Result<(), AuthError> {
        self.put("access", &tokens.access_token)?;
        match &tokens.refresh_token {
            Some(refresh) => self.put("refresh", refresh)?,
            None => {
                self.remove("refresh")?;
            }
        }
        let record = Record {
            registration: registration.clone(),
            expires_at: tokens.expires_at,
        };
        let json = serde_json::to_string(&record)
            .map_err(|_| AuthError::Store("the sign-in record could not be written".to_owned()))?;
        self.put("meta", &json)
    }

    /// The stored sign-in, or `None` where there is none (or only part of one).
    pub(crate) fn load(&self) -> Result<Option<(Registration, TokenSet)>, AuthError> {
        let Some(meta) = self.get("meta")? else {
            return Ok(None);
        };
        let Some(access) = self.get("access")? else {
            return Ok(None);
        };
        let record: Record = serde_json::from_str(&meta)
            .map_err(|_| AuthError::Store("the stored sign-in record is unreadable".to_owned()))?;
        let refresh_token = self.get("refresh")?;
        Ok(Some((
            record.registration,
            TokenSet {
                access_token: access,
                refresh_token,
                expires_at: record.expires_at,
            },
        )))
    }

    /// Removes every entry. Returns whether anything was stored.
    pub(crate) fn delete(&self) -> Result<bool, AuthError> {
        let mut found = false;
        for part in ["meta", "access", "refresh"] {
            found |= self.remove(part)?;
        }
        Ok(found)
    }

    fn put(&self, part: &str, value: &str) -> Result<(), AuthError> {
        self.keys.set(&self.name(part), value).map_err(store_error)
    }

    fn get(&self, part: &str) -> Result<Option<String>, AuthError> {
        match self.keys.get(&self.name(part)) {
            Ok(value) => Ok(Some(value)),
            Err(KeyStoreError::Missing) => Ok(None),
            Err(error) => Err(store_error(error)),
        }
    }

    fn remove(&self, part: &str) -> Result<bool, AuthError> {
        match self.keys.delete(&self.name(part)) {
            Ok(()) => Ok(true),
            Err(KeyStoreError::Missing) => Ok(false),
            Err(error) => Err(store_error(error)),
        }
    }
}

fn store_error(error: KeyStoreError) -> AuthError {
    AuthError::Store(match error {
        KeyStoreError::Unavailable => {
            "no OS key store is available here to keep the sign-in".to_owned()
        }
        KeyStoreError::Failed(reason) => format!("the OS key store failed: {reason}"),
        KeyStoreError::Missing => "the OS key store has no such entry".to_owned(),
    })
}
