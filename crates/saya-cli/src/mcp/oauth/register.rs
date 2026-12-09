//! Dynamic client registration (RFC 7591): asking the authorization server for
//! a `client_id`, as a public client with a loopback redirect.
//!
//! No client secret is requested or kept. The redirect URI registered is the
//! exact one this login listens on, so the server can refuse a code request that
//! names any other.

use reqwest::Client;
use serde_json::{Value, json};

use super::AuthError;
use super::http::{self, MAX_BODY_BYTES};

/// The ceiling for a client id: far above any real one.
const MAX_CLIENT_ID_BYTES: usize = 512;

pub(super) async fn register(
    client: &Client,
    endpoint: &str,
    redirect_uri: &str,
) -> Result<String, AuthError> {
    let request = client
        .post(endpoint)
        .header("accept", "application/json")
        .json(&json!({
            "client_name": "Saya",
            "redirect_uris": [redirect_uri],
            "grant_types": ["authorization_code", "refresh_token"],
            "response_types": ["code"],
            "token_endpoint_auth_method": "none",
            "application_type": "native",
        }));
    let reply = http::send(request, MAX_BODY_BYTES).await?;
    if !reply.status.is_success() {
        return Err(AuthError::Protocol(
            "the authorization server refused to register Saya".to_owned(),
        ));
    }
    serde_json::from_slice::<Value>(&reply.body)
        .ok()
        .and_then(|value| value.get("client_id")?.as_str().map(str::to_owned))
        .filter(|id| {
            !id.is_empty()
                && id.len() <= MAX_CLIENT_ID_BYTES
                && id.bytes().all(|b| (0x21..=0x7e).contains(&b))
        })
        .ok_or_else(|| {
            AuthError::Protocol("the registration response carried no usable client_id".to_owned())
        })
}
