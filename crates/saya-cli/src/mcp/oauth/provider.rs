//! The transport's view of a sign-in: a valid access token on request.
//!
//! The provider is opened once per server at connect time. It refuses to open
//! where there is no sign-in or where the stored one was issued for a different
//! URL than the configuration now names — the token is never offered to an
//! origin it was not granted for. After that it answers two questions: the
//! token to send now (refreshing one that is about to end), and a new token
//! after the server rejected the old one.
//!
//! Refreshes are serialised, and a caller that lost the race takes the winner's
//! token instead of spending the refresh token twice — a rotating refresh token
//! is single-use, so a second use would sign the user out. What a refresh gives
//! is kept only in place of what it was made from: a sign-out, or another
//! sign-in, that came first stands, and this session follows it.

use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex};

use reqwest::Client;
use saya_config::KeyStore;

use super::AuthError;
use super::store::{Registration, Renewed, SignedIn, TokenSet, TokenStore};
use super::token::{self, EXPIRY_SKEW_SECS};

const NOTHING: u8 = 0;
const SIGN_IN: u8 = 1;
const REFUSED: u8 = 2;

/// What a server is waiting for from the person: set where that is found out,
/// read where the server is listed or was tested.
#[derive(Clone, Default)]
pub(crate) struct SignInFlag(Arc<AtomicU8>);

impl SignInFlag {
    /// Whether it uses sign-in, and there is none or it has ended.
    pub(crate) fn needed(&self) -> bool {
        self.0.load(Ordering::Acquire) == SIGN_IN
    }

    /// Whether it uses no sign-in and refused what it was sent (HTTP 401).
    pub(crate) fn refused(&self) -> bool {
        self.0.load(Ordering::Acquire) == REFUSED
    }

    pub(crate) fn set(&self, needed: bool) {
        let now = if needed { SIGN_IN } else { NOTHING };
        self.0.store(now, Ordering::Release);
    }

    pub(crate) fn refuse(&self) {
        self.0.store(REFUSED, Ordering::Release);
    }

    fn note(&self, error: AuthError) -> AuthError {
        use AuthError::{Expired, NotSignedIn, WrongResource};
        if matches!(error, NotSignedIn(_) | WrongResource(_) | Expired(_)) {
            self.set(true);
        }
        error
    }
}

struct Held {
    registration: Registration,
    tokens: TokenSet,
    /// What the store had when it was last read or written: while it is
    /// unchanged, what is held here is the newer.
    stored: SignedIn,
}

impl Held {
    fn of(stored: SignedIn) -> Self {
        let (registration, tokens) = stored.clone();
        Self {
            registration,
            tokens,
            stored,
        }
    }
}

pub(crate) struct TokenProvider {
    server: String,
    store: TokenStore,
    client_secret: Option<String>,
    state: Mutex<Held>,
    gate: tokio::sync::Mutex<()>,
    flag: SignInFlag,
}

impl TokenProvider {
    /// Loads the stored sign-in for `server`, which must have been issued for
    /// `resource`. A configured client secret is held for refreshes only.
    pub(crate) fn open(
        server: &str,
        resource: &str,
        keys: Arc<dyn KeyStore>,
        client_secret: Option<String>,
        flag: &SignInFlag,
    ) -> Result<Self, AuthError> {
        Self::load(server, resource, keys, client_secret, flag).map_err(|error| flag.note(error))
    }

    fn load(
        server: &str,
        resource: &str,
        keys: Arc<dyn KeyStore>,
        client_secret: Option<String>,
        flag: &SignInFlag,
    ) -> Result<Self, AuthError> {
        let store = TokenStore::new(keys, server);
        let stored = store
            .load()?
            .ok_or_else(|| AuthError::NotSignedIn(server.to_owned()))?;
        if stored.0.resource != resource {
            return Err(AuthError::WrongResource(server.to_owned()));
        }
        Ok(Self {
            server: server.to_owned(),
            store,
            client_secret,
            state: Mutex::new(Held::of(stored)),
            gate: tokio::sync::Mutex::new(()),
            flag: flag.clone(),
        })
    }

    /// The access token as it stands, for redaction. Never logged.
    pub(crate) fn current(&self) -> String {
        self.lock().tokens.access_token.clone()
    }

    /// The client secret, for redaction. Never logged.
    pub(crate) fn client_secret(&self) -> Option<&str> {
        self.client_secret.as_deref()
    }

    /// The token to send now, refreshed first when it is about to end.
    pub(crate) async fn access_token(&self, client: &Client) -> Result<String, AuthError> {
        let (access, expires_at) = {
            let state = self.lock();
            (state.tokens.access_token.clone(), state.tokens.expires_at)
        };
        match expires_at {
            Some(end) if end <= token::now_secs() + EXPIRY_SKEW_SECS => {
                self.renew(client, &access).await
            }
            _ => Ok(access),
        }
    }

    /// A new token after the server rejected `rejected`. If another caller has
    /// already replaced it, that one is returned and nothing is spent.
    pub(crate) async fn renew(&self, client: &Client, rejected: &str) -> Result<String, AuthError> {
        let _serialised = self.gate.lock().await;
        let renewed = self.renew_once(client, rejected).await;
        if renewed.is_ok() {
            self.flag.set(false);
        }
        renewed.map_err(|error| self.flag.note(error))
    }

    /// The server refused a token it had only just issued.
    pub(crate) fn rejected(&self) {
        self.flag.set(true);
    }

    async fn renew_once(&self, client: &Client, rejected: &str) -> Result<String, AuthError> {
        if self.current() != rejected {
            return Ok(self.current());
        }
        if self.take_up_stored()? {
            let held = self.lock();
            let ending = |end| end <= token::now_secs() + EXPIRY_SKEW_SECS;
            if !held.tokens.expires_at.is_some_and(ending) {
                return Ok(held.tokens.access_token.clone());
            }
        }
        let (registration, refresh_token) = {
            let held = self.lock();
            (held.registration.clone(), held.tokens.refresh_token.clone())
        };
        let refresh_token = refresh_token.ok_or_else(|| AuthError::Expired(self.server.clone()))?;
        let renewed = token::refresh(
            client,
            &registration,
            self.client_secret.as_deref(),
            &refresh_token,
            &self.server,
        )
        .await;
        let renewed = match renewed {
            Ok(renewed) => renewed,
            Err(AuthError::Expired(server)) => {
                // Spent for good: what is stored says so from now on.
                let mut ended = self.lock().tokens.clone();
                ended.refresh_token = None;
                ended.expires_at = Some(0);
                return self.keep(ended)?.ok_or(AuthError::Expired(server));
            }
            Err(error) => return Err(error),
        };
        let access = renewed.access_token.clone();
        Ok(self.keep(renewed)?.unwrap_or(access))
    }

    /// Takes up a sign-in made since this one was read, and says whether there
    /// was one. A sign-out made since ends this one too.
    fn take_up_stored(&self) -> Result<bool, AuthError> {
        let found = match self.store.load() {
            Ok(Some(found)) => found,
            Ok(None) => return Err(AuthError::NotSignedIn(self.server.clone())),
            // The store cannot say: go on with what is held.
            Err(_) => return Ok(false),
        };
        let mut held = self.lock();
        if found == held.stored {
            return Ok(false);
        }
        if found.0.resource != held.registration.resource {
            return Err(AuthError::WrongResource(self.server.clone()));
        }
        *held = Held::of(found);
        Ok(true)
    }

    /// Stores and holds `tokens`, renewed from what is held. Where the person
    /// has signed in again meanwhile, that is taken up instead and its access
    /// token returned; where they signed out, this session's sign-in ends too.
    fn keep(&self, tokens: TokenSet) -> Result<Option<String>, AuthError> {
        let from = self.lock().stored.clone();
        match self.store.renew(&from, &tokens) {
            Ok(Renewed::Gone) => return Err(AuthError::NotSignedIn(self.server.clone())),
            Ok(Renewed::Replaced) => {
                if self.take_up_stored()? {
                    return Ok(Some(self.current()));
                }
            }
            Ok(Renewed::Kept) => {
                let mut held = self.lock();
                held.stored = (from.0, tokens.clone());
                held.tokens = tokens;
            }
            // Keep the session going even if the store refuses the new tokens:
            // the next session then says to sign in again, which is the honest
            // outcome.
            Err(_) => self.lock().tokens = tokens,
        }
        Ok(None)
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Held> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}
