//! The Application Default Credentials file, whichever kind it is: the
//! `authorized_user` file `gcloud auth application-default login` writes or a
//! `service_account` key. One bounded read, then the kind picks the grant.

use super::{
    GoogleAuthorizedUser, auth::TokenSource, gcp_adc::read_bounded,
    gcp_service_account::GoogleServiceAccount,
};
use crate::ProviderError;
use serde::Deserialize;
use std::{path::Path, sync::Arc};

/// A parsed credentials file.
pub enum GoogleCredentials {
    AuthorizedUser(GoogleAuthorizedUser),
    ServiceAccount(Box<GoogleServiceAccount>),
}

impl std::fmt::Debug for GoogleCredentials {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("GoogleCredentials(<redacted>)")
    }
}

#[derive(Deserialize)]
struct Kind {
    #[serde(rename = "type")]
    kind: Option<String>,
}

impl GoogleCredentials {
    /// Reads `path` (at most 64 KiB) and parses it. `token_host` replaces
    /// Google's token host when stated.
    pub fn from_file(path: &Path, token_host: Option<&str>) -> Result<Self, ProviderError> {
        Self::from_json(&read_bounded(path)?, token_host)
    }

    /// Parses the credentials JSON by its `type`.
    pub fn from_json(bytes: &[u8], token_host: Option<&str>) -> Result<Self, ProviderError> {
        let kind: Kind = serde_json::from_slice(bytes).map_err(|_| {
            ProviderError::Configuration(
                "the Application Default Credentials file is not valid JSON".into(),
            )
        })?;
        match kind.kind.as_deref() {
            Some("service_account") => GoogleServiceAccount::from_json(bytes, token_host)
                .map(|account| Self::ServiceAccount(Box::new(account))),
            _ => GoogleAuthorizedUser::from_json(bytes, token_host).map(Self::AuthorizedUser),
        }
    }

    /// The quota project the file states, if any.
    pub fn quota_project(&self) -> Option<&str> {
        match self {
            Self::AuthorizedUser(user) => user.quota_project(),
            Self::ServiceAccount(account) => account.quota_project(),
        }
    }

    /// The grant that mints access tokens from this file.
    pub fn token_source(self) -> Arc<dyn TokenSource> {
        match self {
            Self::AuthorizedUser(user) => Arc::new(user),
            Self::ServiceAccount(account) => Arc::new(*account),
        }
    }
}
