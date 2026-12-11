//! The token endpoint: the code exchange and the refresh, and the one reader of
//! what it answers.
//!
//! A response is untrusted: the reader is total, takes only the fields it
//! needs, and refuses a token that could not be sent as a header value (a
//! control character in a bearer token is a header-injection attempt, not a
//! credential).

use std::time::{SystemTime, UNIX_EPOCH};

use reqwest::Client;
use serde_json::Value;
use url::form_urlencoded::Serializer;

use super::AuthError;
use super::http::{self, MAX_BODY_BYTES};
use super::store::{Registration, TokenAuth, TokenSet};

/// A token's byte ceiling: far above any real one, far below a memory problem.
const MAX_TOKEN_BYTES: usize = 16 * 1024;

/// An access token is refreshed this long before it ends, so a call that
/// starts with a valid token does not finish with an expired one.
pub(super) const EXPIRY_SKEW_SECS: u64 = 30;

/// A lifetime longer than this is clamped: the server's word is not a reason to
/// trust a token for a decade.
const MAX_LIFETIME_SECS: u64 = 365 * 24 * 3600;

pub(super) fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

/// Exchanges an authorization code for tokens.
pub(super) async fn exchange_code(
    client: &Client,
    registration: &Registration,
    client_secret: Option<&str>,
    code: &str,
    verifier: &str,
    redirect_uri: &str,
) -> Result<TokenSet, AuthError> {
    let body = Serializer::new(String::new())
        .append_pair("grant_type", "authorization_code")
        .append_pair("code", code)
        .append_pair("redirect_uri", redirect_uri)
        .append_pair("client_id", &registration.client_id)
        .append_pair("code_verifier", verifier)
        .append_pair("resource", &registration.resource)
        .finish();
    let target = Target {
        registration,
        client_secret,
    };
    post(client, &target, body, None, "").await
}

/// Trades a refresh token for a new access token. A refusal of the grant is
/// [`AuthError::Expired`]: the user has to sign in again.
pub(super) async fn refresh(
    client: &Client,
    registration: &Registration,
    client_secret: Option<&str>,
    refresh_token: &str,
    server: &str,
) -> Result<TokenSet, AuthError> {
    let body = Serializer::new(String::new())
        .append_pair("grant_type", "refresh_token")
        .append_pair("refresh_token", refresh_token)
        .append_pair("client_id", &registration.client_id)
        .append_pair("resource", &registration.resource)
        .finish();
    let target = Target {
        registration,
        client_secret,
    };
    post(client, &target, body, Some(refresh_token), server).await
}

/// Where a token request goes and who it says it is from.
struct Target<'a> {
    registration: &'a Registration,
    client_secret: Option<&'a str>,
}

async fn post(
    client: &Client,
    target: &Target<'_>,
    body: String,
    previous_refresh: Option<&str>,
    server: &str,
) -> Result<TokenSet, AuthError> {
    // `client_secret_post`: the secret rides in the body, which is never logged.
    let body = match (target.client_secret, target.registration.token_auth) {
        (Some(secret), TokenAuth::Post) => Serializer::new(body)
            .append_pair("client_secret", secret)
            .finish(),
        _ => body,
    };
    let mut request = client
        .post(&target.registration.token_endpoint)
        .header("content-type", "application/x-www-form-urlencoded")
        .header("accept", "application/json")
        .body(body);
    if let Some(secret) = target.client_secret
        && target.registration.token_auth != TokenAuth::Post
    {
        // RFC 6749 2.3.1: HTTP Basic with both parts form-encoded. reqwest
        // marks the header sensitive, so no debug output shows it.
        request = request.basic_auth(
            form_encode(&target.registration.client_id),
            Some(form_encode(secret)),
        );
    }
    let reply = http::send(request, MAX_BODY_BYTES).await?;
    if !reply.status.is_success() {
        return Err(refusal(&reply.body, server));
    }
    parse_tokens(&reply.body, previous_refresh, now_secs())
}

fn form_encode(part: &str) -> String {
    Serializer::new(String::new())
        .append_key_only(part)
        .finish()
}

/// The server's `error` code as an error. `invalid_grant` is the one that
/// means "sign in again".
fn refusal(body: &[u8], server: &str) -> AuthError {
    let code = serde_json::from_slice::<Value>(body)
        .ok()
        .and_then(|value| value.get("error")?.as_str().map(str::to_owned))
        .filter(|code| {
            code.len() <= 64 && code.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        });
    match code.as_deref() {
        Some("invalid_grant") if !server.is_empty() => AuthError::Expired(server.to_owned()),
        Some(code) => AuthError::Protocol(format!(
            "the authorization server refused the request ({code})"
        )),
        None => AuthError::Protocol("the authorization server refused the request".to_owned()),
    }
}

/// Reads one token response. A refresh that does not rotate the refresh token
/// keeps the one it was given.
pub(super) fn parse_tokens(
    body: &[u8],
    previous_refresh: Option<&str>,
    now: u64,
) -> Result<TokenSet, AuthError> {
    let bad = |why: &str| AuthError::Protocol(format!("the token response {why}"));
    let value: Value = serde_json::from_slice(body).map_err(|_| bad("was not JSON"))?;
    let access = value
        .get("access_token")
        .and_then(Value::as_str)
        .filter(|token| is_header_safe(token))
        .ok_or_else(|| bad("carried no usable access_token"))?;
    let kind = value.get("token_type").and_then(Value::as_str);
    if !kind.is_some_and(|kind| kind.eq_ignore_ascii_case("bearer")) {
        return Err(bad("was not a bearer token"));
    }
    let refresh_token = match value.get("refresh_token") {
        None | Some(Value::Null) => previous_refresh.map(str::to_owned),
        Some(Value::String(token)) if is_header_safe(token) => Some(token.clone()),
        Some(_) => return Err(bad("carried an unusable refresh_token")),
    };
    let expires_at = value
        .get("expires_in")
        .and_then(Value::as_u64)
        .map(|seconds| now.saturating_add(seconds.min(MAX_LIFETIME_SECS)));
    Ok(TokenSet {
        access_token: access.to_owned(),
        refresh_token,
        expires_at,
    })
}

/// A token that can be a header value and a store entry: visible ASCII only,
/// bounded, non-empty.
fn is_header_safe(token: &str) -> bool {
    !token.is_empty()
        && token.len() <= MAX_TOKEN_BYTES
        && token.bytes().all(|b| (0x21..=0x7e).contains(&b))
}
