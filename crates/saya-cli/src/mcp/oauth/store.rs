//! Where a sign-in lives: the OS key store, under a few entries per server.
//!
//! Tokens never go to config, a session, a log, or history. They are split
//! across entries, the access token, the refresh token, and a small record of
//! which server and client they belong to, because a platform store may bound
//! one entry's size (Windows Credential Manager does), and a signed access token
//! can be large.
//!
//! The entries are one sign-in to whoever uses this:
//!
//! - every change is made in one [`turn`](KeyStore::turn) at the store, which
//!   all processes share;
//! - the record goes first when a sign-in is replaced or removed and comes last
//!   when one is written, so what is half-written has no record; a write that
//!   fails takes back what it wrote;
//! - the record names the tokens it is for, by a digest. Tokens beside another
//!   record are no sign-in.
//!
//! The record binds the tokens to the exact URL they were issued for. A
//! configuration whose `url` later changes does not inherit them: the access
//! token goes to the origin it was granted for and to no other.
//!
//! Versions before 0.5.13 share the store, take no turns and write no digest.
//! They renew without looking, so what one writes counts only if its client is
//! not one whose sign-in was ended here ([`ENDED`]).

use std::sync::Arc;
use std::time::Duration;

use saya_config::{KeyStore, KeyStoreError, Turn};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::{AuthError, addresses};

/// A change waits this long for its turn: another may be waiting for the
/// person to unlock the key store.
const CHANGE_WAIT: Duration = Duration::from_secs(30);
/// A read waits less and then goes on: the record's digest holds without a turn.
const READ_WAIT: Duration = Duration::from_secs(5);

/// The entries of a sign-in, the record first.
const PARTS: [&str; 3] = ["meta", "access", "refresh"];
/// The clients whose sign-in to this server was ended or replaced, latest last.
const ENDED: &str = "ended";
const MAX_ENDED: usize = 8;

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

/// One stored sign-in: what it is for, and its tokens.
pub(crate) type SignedIn = (Registration, TokenSet);

#[derive(Serialize, Deserialize)]
struct Record {
    #[serde(flatten)]
    registration: Registration,
    expires_at: Option<u64>,
    /// The digest of the tokens this is the record of.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    tokens: Option<String>,
}

fn digest(parts: &[&str]) -> String {
    let mut hash = Sha256::new();
    for part in parts {
        hash.update((part.len() as u64).to_le_bytes());
        hash.update(part);
    }
    format!("{:x}", hash.finalize())
}

fn digest_of(access: &str, refresh: Option<&str>) -> String {
    digest(&[&[access], refresh.as_slice()].concat())
}

/// What became of renewed tokens.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Renewed {
    Kept,
    /// Someone signed in again since: theirs stays.
    Replaced,
    /// Someone signed out since: that stays.
    Gone,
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

    /// Waits for the store. The turn ends when it is dropped.
    fn turn(&self) -> Result<Turn, AuthError> {
        self.keys.turn(CHANGE_WAIT).map_err(store_error)
    }

    /// Stores a new sign-in in place of any other, if `wanted` still says so
    /// once nobody else can change the store. Where it fails, none is left.
    pub(crate) fn save(
        &self,
        registration: &Registration,
        tokens: &TokenSet,
        wanted: &dyn Fn() -> bool,
    ) -> Result<(), AuthError> {
        let _turn = self.turn()?;
        if !wanted() {
            return Err(AuthError::Changed);
        }
        self.end()?;
        self.write(registration, tokens)
    }

    /// Stores renewed `tokens` if the store still holds `from`, which they
    /// were renewed from.
    pub(crate) fn renew(&self, from: &SignedIn, tokens: &TokenSet) -> Result<Renewed, AuthError> {
        let _turn = self.turn()?;
        match self.read()? {
            None => Ok(Renewed::Gone),
            Some(now) if now != *from => Ok(Renewed::Replaced),
            Some(_) => {
                self.remove("meta")?;
                self.write(&from.0, tokens).map(|()| Renewed::Kept)
            }
        }
    }

    /// Removes the sign-in. Returns whether anything was stored.
    pub(crate) fn delete(&self) -> Result<bool, AuthError> {
        let _turn = self.turn()?;
        self.end()
    }

    /// The stored sign-in, or `None` where there is none (or only part of one).
    pub(crate) fn load(&self) -> Result<Option<SignedIn>, AuthError> {
        let _turn = self.keys.turn(READ_WAIT).ok();
        self.read()
    }

    fn read(&self) -> Result<Option<SignedIn>, AuthError> {
        let Some(meta) = self.get("meta")? else {
            return Ok(None);
        };
        let Some(access_token) = self.get("access")? else {
            return Ok(None);
        };
        let record: Record = serde_json::from_str(&meta)
            .map_err(|_| AuthError::Store("the stored sign-in record is unreadable".to_owned()))?;
        let refresh_token = self.get("refresh")?;
        let registration = record.registration;
        let whole = match record.tokens {
            Some(named) => named == digest_of(&access_token, refresh_token.as_deref()),
            None => !self.ended()?.contains(&digest(&[&registration.client_id])),
        };
        // One made before a server elsewhere could not name this computer.
        if !whole || !addresses::may_name(&registration.resource, &registration.token_endpoint) {
            return Ok(None);
        }
        Ok(Some((
            registration,
            TokenSet {
                access_token,
                refresh_token,
                expires_at: record.expires_at,
            },
        )))
    }

    /// Writes all entries, the record last; the record there was is gone.
    fn write(&self, registration: &Registration, tokens: &TokenSet) -> Result<(), AuthError> {
        let written = self.write_parts(registration, tokens);
        if written.is_err() {
            for part in PARTS {
                let _ = self.remove(part);
            }
        }
        written
    }

    fn write_parts(&self, registration: &Registration, tokens: &TokenSet) -> Result<(), AuthError> {
        let refresh = tokens.refresh_token.as_deref();
        let record = Record {
            registration: registration.clone(),
            expires_at: tokens.expires_at,
            tokens: Some(digest_of(&tokens.access_token, refresh)),
        };
        let json = serde_json::to_string(&record)
            .map_err(|_| AuthError::Store("the sign-in record could not be written".to_owned()))?;
        self.put("access", &tokens.access_token)?;
        match refresh {
            Some(refresh) => self.put("refresh", refresh)?,
            None => {
                self.remove("refresh")?;
            }
        }
        self.put("meta", &json)
    }

    /// Removes every entry, the record first, and notes whose it was. Returns
    /// whether there was any.
    fn end(&self) -> Result<bool, AuthError> {
        let record = self.get("meta").ok().flatten();
        let mut found = false;
        let mut failed = None;
        for part in PARTS {
            match self.remove(part) {
                Ok(there) => found |= there,
                Err(error) => failed = failed.or(Some(error)),
            }
        }
        if let Some(error) = failed {
            return Err(error);
        }
        let record = record.and_then(|meta| serde_json::from_str::<Record>(&meta).ok());
        if let Some(record) = record {
            let client = digest(&[&record.registration.client_id]);
            let mut ended = self.ended().unwrap_or_default();
            ended.retain(|one| *one != client);
            ended.push(client);
            let from = ended.len().saturating_sub(MAX_ENDED);
            // Only what an older version writes is held against this.
            let _ = self.put(ENDED, &ended[from..].join(" "));
        }
        Ok(found)
    }

    fn ended(&self) -> Result<Vec<String>, AuthError> {
        let ended = self.get(ENDED)?.unwrap_or_default();
        Ok(ended.split_whitespace().map(str::to_owned).collect())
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
