//! Finding out where to sign in.
//!
//! A protected MCP server says which authorization server vouches for it
//! (RFC 9728), and that server says where its endpoints are (RFC 8414). Both
//! documents are attacker-influenced input — the first comes from the very
//! server being signed in to — so each is checked before anything is sent
//! anywhere because of it:
//!
//! - the protected-resource document must be fetched from the server's own
//!   origin and must name that origin as its resource, so a server cannot point
//!   the login at someone else's metadata;
//! - the server metadata must name the issuer it was fetched for;
//! - every endpoint passes the same URL rule as the server's own `url`, and
//!   only a server on this computer may name an address on it ([`may_name`]);
//! - `S256` PKCE and the authorization-code grant must not be ruled out.
//!
//! Requests carry no configured header and follow no redirect.

use reqwest::{Client, StatusCode};
use serde_json::Value;
use url::Url;

use super::AuthError;
use super::addresses::may_name;
use super::http::{self, MAX_BODY_BYTES};
use super::pkce::METHOD;

/// What discovery settled on.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct AuthServer {
    pub(super) issuer: String,
    /// Whether it says that its answers name it (RFC 9207).
    pub(super) names_itself: bool,
    pub(super) authorization_endpoint: String,
    pub(super) token_endpoint: String,
    pub(super) registration_endpoint: Option<String>,
    /// `token_endpoint_auth_methods_supported`, when the metadata states it.
    pub(super) auth_methods: Option<Vec<String>>,
}

/// The most methods and the longest name kept from the metadata: a list the
/// server controls is bounded before anything reads it.
const MAX_AUTH_METHODS: usize = 16;
const MAX_AUTH_METHOD_BYTES: usize = 64;

pub(super) async fn discover(client: &Client, resource: &str) -> Result<AuthServer, AuthError> {
    let resource_url = parse(resource)?;
    let issuer = match protected_resource(client, &resource_url).await? {
        Some(issuer) => issuer,
        // A server that publishes no resource metadata is its own authorization
        // server, which is how the first revision of the protocol worked.
        None => origin_of(&resource_url),
    };
    server_metadata(client, &issuer, resource).await
}

/// Whether the server at `resource` says that people sign in to it. Only that
/// server is asked, by the discovery a sign-in begins with, and anything it
/// says that a sign-in would refuse is a no.
pub(crate) async fn offers_sign_in(resource: &str) -> bool {
    let offered = async {
        let url = parse(resource)?;
        let client = http::client(http::is_loopback(&url))?;
        if protected_resource(&client, &url).await?.is_some() {
            return Ok(true);
        }
        server_metadata(&client, &origin_of(&url), resource).await?;
        Ok::<_, AuthError>(true)
    };
    offered.await.unwrap_or(false)
}

/// The authorization server a protected resource names, or `None` where the
/// resource publishes no metadata at all.
async fn protected_resource(client: &Client, resource: &Url) -> Result<Option<String>, AuthError> {
    let mut candidates = Vec::new();
    if let Some(advertised) = challenge_metadata_url(client, resource).await {
        candidates.push(advertised);
    }
    let origin = origin_of(resource);
    let path = resource.path().trim_end_matches('/');
    if !path.is_empty() {
        candidates.push(format!(
            "{origin}/.well-known/oauth-protected-resource{path}"
        ));
    }
    candidates.push(format!("{origin}/.well-known/oauth-protected-resource"));
    for candidate in candidates {
        let Some(document) = fetch_json(client, &candidate).await? else {
            continue;
        };
        if let Some(named) = document.get("resource").and_then(Value::as_str)
            && !same_origin(named, resource)
        {
            return Err(AuthError::Protocol(
                "the server's resource metadata names a different server".to_owned(),
            ));
        }
        let servers = document
            .get("authorization_servers")
            .and_then(Value::as_array)
            .ok_or_else(|| {
                AuthError::Protocol(
                    "the server's resource metadata names no authorization server".to_owned(),
                )
            })?;
        return servers
            .iter()
            .filter_map(Value::as_str)
            .find(|issuer| may_name(resource.as_str(), issuer))
            .map(|issuer| Some(issuer.to_owned()))
            .ok_or_else(|| {
                AuthError::Protocol(
                    "the server names no authorization server SAYA may use".to_owned(),
                )
            });
    }
    Ok(None)
}

/// The metadata URL the server's own `401` advertises, if it advertises one on
/// its own origin. A URL anywhere else is ignored: it would let the server
/// aim this request at a host of its choosing.
async fn challenge_metadata_url(client: &Client, resource: &Url) -> Option<String> {
    let probe = client
        .post(resource.as_str())
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream")
        .body(r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#);
    let reply = http::send(probe, MAX_BODY_BYTES).await.ok()?;
    if reply.status != StatusCode::UNAUTHORIZED {
        return None;
    }
    let advertised = metadata_param(reply.challenge()?)?;
    same_origin(&advertised, resource).then_some(advertised)
}

/// The `resource_metadata="…"` parameter of a `WWW-Authenticate` challenge.
pub(super) fn metadata_param(challenge: &str) -> Option<String> {
    let at = challenge.find("resource_metadata=")? + "resource_metadata=".len();
    let rest = challenge.get(at..)?;
    let value = match rest.strip_prefix('"') {
        Some(quoted) => quoted.split('"').next()?,
        None => rest.split([',', ' ']).next()?,
    };
    (!value.is_empty()).then(|| value.to_owned())
}

/// The metadata of `issuer`, validated as what `resource` may name.
async fn server_metadata(
    client: &Client,
    issuer: &str,
    resource: &str,
) -> Result<AuthServer, AuthError> {
    let issuer_url = parse(issuer)?;
    let origin = origin_of(&issuer_url);
    let path = issuer_url.path().trim_end_matches('/');
    let mut candidates = vec![
        format!("{origin}/.well-known/oauth-authorization-server{path}"),
        format!("{origin}/.well-known/openid-configuration{path}"),
    ];
    if !path.is_empty() {
        candidates.push(format!("{origin}{path}/.well-known/openid-configuration"));
    }
    for candidate in candidates {
        let Some(document) = fetch_json(client, &candidate).await? else {
            continue;
        };
        return validate(&document, issuer, resource);
    }
    Err(AuthError::Protocol(
        "the authorization server publishes no metadata SAYA can read".to_owned(),
    ))
}

fn validate(document: &Value, issuer: &str, resource: &str) -> Result<AuthServer, AuthError> {
    let bad = |why: &str| AuthError::Protocol(format!("the authorization server's metadata {why}"));
    let named = document.get("issuer").and_then(Value::as_str);
    if named.map(|n| n.trim_end_matches('/')) != Some(issuer.trim_end_matches('/')) {
        return Err(bad("names a different issuer than it was fetched for"));
    }
    let endpoint = |field: &str| -> Result<Option<String>, AuthError> {
        match document.get(field).and_then(Value::as_str) {
            None => Ok(None),
            Some(url) if may_name(resource, url) => Ok(Some(url.to_owned())),
            Some(_) => Err(bad(&format!("has an unusable {field}"))),
        }
    };
    let authorization_endpoint =
        endpoint("authorization_endpoint")?.ok_or_else(|| bad("has no authorization_endpoint"))?;
    let token_endpoint = endpoint("token_endpoint")?.ok_or_else(|| bad("has no token_endpoint"))?;
    let registration_endpoint = endpoint("registration_endpoint")?;
    let lists = |field: &str, wanted: &str| -> bool {
        document
            .get(field)
            .and_then(Value::as_array)
            .is_none_or(|items| items.iter().any(|item| item.as_str() == Some(wanted)))
    };
    if !lists("code_challenge_methods_supported", METHOD) {
        return Err(bad("does not support S256 PKCE"));
    }
    if !lists("grant_types_supported", "authorization_code") {
        return Err(bad("does not support the authorization code grant"));
    }
    let auth_methods = document
        .get("token_endpoint_auth_methods_supported")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .filter(|method| method.len() <= MAX_AUTH_METHOD_BYTES)
                .take(MAX_AUTH_METHODS)
                .map(str::to_owned)
                .collect()
        });
    let names_itself = document.get("authorization_response_iss_parameter_supported");
    Ok(AuthServer {
        issuer: issuer.to_owned(),
        names_itself: names_itself.and_then(Value::as_bool) == Some(true),
        authorization_endpoint,
        token_endpoint,
        registration_endpoint,
        auth_methods,
    })
}

/// A JSON object at `url`, or `None` for a `404` and its kin.
async fn fetch_json(client: &Client, url: &str) -> Result<Option<Value>, AuthError> {
    let reply = http::send(
        client.get(url).header("accept", "application/json"),
        MAX_BODY_BYTES,
    )
    .await?;
    if !reply.status.is_success() {
        return Ok(None);
    }
    match serde_json::from_slice::<Value>(&reply.body) {
        Ok(value) if value.is_object() => Ok(Some(value)),
        _ => Ok(None),
    }
}

fn parse(raw: &str) -> Result<Url, AuthError> {
    Url::parse(raw)
        .map_err(|_| AuthError::Protocol("a URL in the metadata is not valid".to_owned()))
}

/// `scheme://host[:port]`, with no trailing slash.
fn origin_of(url: &Url) -> String {
    url.origin().ascii_serialization()
}

fn same_origin(candidate: &str, resource: &Url) -> bool {
    Url::parse(candidate).is_ok_and(|url| url.origin() == resource.origin())
}
