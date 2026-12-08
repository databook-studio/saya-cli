//! PKCE (RFC 7636), `S256` only: the proof that the program exchanging an
//! authorization code is the program that asked for it.
//!
//! The `plain` method is never offered. It would make the challenge equal to
//! the verifier, so anything that saw the authorization request could redeem
//! the code.

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use sha2::{Digest, Sha256};

use super::random;

/// One login's verifier and its challenge.
pub(super) struct Pkce {
    verifier: String,
    challenge: String,
}

impl Pkce {
    /// A fresh pair: a 256-bit verifier (43 characters, the RFC's minimum).
    pub(super) fn generate() -> Result<Self, String> {
        Ok(Self::from_verifier(random::token(32)?))
    }

    pub(super) fn from_verifier(verifier: String) -> Self {
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
        Self {
            verifier,
            challenge,
        }
    }

    /// Sent with the code exchange and nowhere else.
    pub(super) fn verifier(&self) -> &str {
        &self.verifier
    }

    /// Sent with the authorization request.
    pub(super) fn challenge(&self) -> &str {
        &self.challenge
    }
}

/// The method every request states.
pub(super) const METHOD: &str = "S256";
