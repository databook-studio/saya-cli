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
//! is single-use, so a second use would sign the user out.

use std::sync::{Arc, Mutex};

use reqwest::Client;
use saya_config::KeyStore;

use super::AuthError;
use super::store::{Registration, TokenSet, TokenStore};
use super::token::{self, EXPIRY_SKEW_SECS};

pub(crate) struct TokenProvider {
    server: String,
    store: TokenStore,
    client_secret: Option<String>,
    state: Mutex<(Registration, TokenSet)>,
    gate: tokio::sync::Mutex<()>,
}

impl TokenProvider {
    /// Loads the stored sign-in for `server`, which must have been issued for
    /// `resource`. A configured client secret is held for refreshes only.
    pub(crate) fn open(
        server: &str,
        resource: &str,
        keys: Arc<dyn KeyStore>,
        client_secret: Option<String>,
    ) -> Result<Self, AuthError> {
        let store = TokenStore::new(keys, server);
        let (registration, tokens) = store
            .load()?
            .ok_or_else(|| AuthError::NotSignedIn(server.to_owned()))?;
        if registration.resource != resource {
            return Err(AuthError::WrongResource(server.to_owned()));
        }
        Ok(Self {
            server: server.to_owned(),
            store,
            client_secret,
            state: Mutex::new((registration, tokens)),
            gate: tokio::sync::Mutex::new(()),
        })
    }

    /// The access token as it stands, for redaction. Never logged.
    pub(crate) fn current(&self) -> String {
        self.lock().1.access_token.clone()
    }

    /// The client secret, for redaction. Never logged.
    pub(crate) fn client_secret(&self) -> Option<&str> {
        self.client_secret.as_deref()
    }

    /// The token to send now, refreshed first when it is about to end.
    pub(crate) async fn access_token(&self, client: &Client) -> Result<String, AuthError> {
        let (access, expires_at) = {
            let state = self.lock();
            (state.1.access_token.clone(), state.1.expires_at)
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
        let (registration, refresh_token, current) = {
            let state = self.lock();
            (
                state.0.clone(),
                state.1.refresh_token.clone(),
                state.1.access_token.clone(),
            )
        };
        if current != rejected {
            return Ok(current);
        }
        let refresh_token = refresh_token.ok_or_else(|| AuthError::Expired(self.server.clone()))?;
        let renewed = token::refresh(
            client,
            &registration,
            self.client_secret.as_deref(),
            &refresh_token,
            &self.server,
        )
        .await?;
        let access = renewed.access_token.clone();
        // Keep the session going even if the store refuses the new tokens: the
        // next session then says to sign in again, which is the honest outcome.
        let _ = self.store.save(&registration, &renewed);
        self.lock().1 = renewed;
        Ok(access)
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, (Registration, TokenSet)> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}
