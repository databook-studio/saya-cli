//! Whether a server is signed in, read from the key store.
//!
//! Only the record's shape is read: whether entries exist, which URL they were
//! issued for, and when the access token ends. The token values are loaded by
//! the store but never leave this function, and the answer is one of five fixed
//! words, so nothing printed from it can carry a credential.

use std::sync::Arc;

use saya_config::KeyStore;

use super::store::TokenStore;
use super::token::now_secs;

/// One server's sign-in, as far as the key store can say.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SignIn {
    SignedIn,
    /// Nothing stored, or what is stored was issued for a different URL and
    /// would not be used.
    SignedOut,
    /// The access token has ended. `refreshable` says whether a refresh token
    /// is kept, so the next session renews it by itself.
    Expired {
        refreshable: bool,
    },
    /// The key store could not be read.
    Unknown,
}

impl SignIn {
    /// The words `saya mcp list` prints.
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::SignedIn => "signed in",
            Self::SignedOut => "signed out",
            Self::Expired { refreshable: true } => "expired, refreshable",
            Self::Expired { refreshable: false } => "expired, sign in again",
            Self::Unknown => "unknown: no key store",
        }
    }

    /// What a host is told: whether a person has to sign in.
    pub(crate) fn state(self) -> &'static str {
        match self {
            Self::SignedIn | Self::Expired { refreshable: true } => "signed-in",
            Self::SignedOut | Self::Expired { refreshable: false } => "needed",
            Self::Unknown => "unknown",
        }
    }

    /// The stable identifier machine output carries.
    pub(crate) fn code(self) -> &'static str {
        match self {
            Self::SignedIn => "signed_in",
            Self::SignedOut => "signed_out",
            Self::Expired { refreshable: true } => "expired_refreshable",
            Self::Expired { refreshable: false } => "expired",
            Self::Unknown => "unknown",
        }
    }
}

/// The sign-in state of `server`, whose configured URL is `resource`.
pub(crate) fn status(server: &str, resource: &str, keys: Arc<dyn KeyStore>) -> SignIn {
    let Ok(stored) = TokenStore::new(keys, server).load() else {
        return SignIn::Unknown;
    };
    let Some((registration, tokens)) = stored else {
        return SignIn::SignedOut;
    };
    if registration.resource != resource {
        return SignIn::SignedOut;
    }
    match tokens.expires_at {
        Some(end) if end <= now_secs() => SignIn::Expired {
            refreshable: tokens.refresh_token.is_some(),
        },
        _ => SignIn::SignedIn,
    }
}
