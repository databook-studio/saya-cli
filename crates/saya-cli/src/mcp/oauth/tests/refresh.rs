//! A signed-in session keeps working: the access token is refreshed before it
//! ends and once after a rejection, and a refresh that cannot happen says to
//! sign in again.

use std::sync::Arc;

use saya_agent::ToolExecutor;
use saya_config::{KeyStore, MemoryKeyStore};
use serde_json::json;

use super::fake_auth::FakeAuth;
use super::flow::{oauth_servers, resolver_over, start};
use crate::mcp::client::remote::tests::harness::{connect, reports};

/// Seeds a stored sign-in for `fake` whose access token is `access`, ending in
/// `expires_in` seconds, issued for the server at `resource`.
pub(super) fn seed(
    keys: &MemoryKeyStore,
    resource: &str,
    access: &str,
    refresh: Option<&str>,
    expires_at: u64,
) {
    keys.set("mcp-oauth:fake:access", access).expect("set");
    if let Some(refresh) = refresh {
        keys.set("mcp-oauth:fake:refresh", refresh).expect("set");
    }
    keys.set(
        "mcp-oauth:fake:meta",
        &json!({
            "resource": resource,
            "client_id": "client-abc",
            "token_endpoint": resource.replace("/mcp", "/token"),
            "expires_at": expires_at,
        })
        .to_string(),
    )
    .expect("set");
}

pub(super) fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("clock")
        .as_secs()
}

#[test]
fn an_access_token_about_to_end_is_refreshed_before_the_first_request() {
    let auth = FakeAuth::new();
    auth.mcp.require_bearer("at-2");
    let server = start(&auth);
    let keys = Arc::new(MemoryKeyStore::new());
    seed(
        &keys,
        &server.url("/mcp"),
        "at-old",
        Some("rt-1"),
        now() + 5,
    );

    let client = connect(&oauth_servers(&server), &resolver_over(&keys)).expect("client");
    assert_eq!(client.definitions().len(), 1, "{}", reports(&client));

    let calls = auth.token_calls();
    assert_eq!(calls.len(), 1, "one refresh, spent once");
    assert!(calls[0].contains(&("grant_type".into(), "refresh_token".into())));
    assert!(calls[0].contains(&("refresh_token".into(), "rt-1".into())));
    assert_eq!(keys.get("mcp-oauth:fake:access").as_deref(), Ok("at-2"));
    assert_eq!(
        keys.get("mcp-oauth:fake:refresh").as_deref(),
        Ok("rt-2"),
        "the rotated token is kept"
    );
}

#[test]
fn a_rejection_mid_session_triggers_one_refresh_and_a_retry() {
    let auth = FakeAuth::new();
    auth.mcp.require_bearer("at-2");
    let server = start(&auth);
    let keys = Arc::new(MemoryKeyStore::new());
    seed(
        &keys,
        &server.url("/mcp"),
        "at-revoked",
        Some("rt-1"),
        now() + 3600,
    );

    let client = connect(&oauth_servers(&server), &resolver_over(&keys)).expect("client");
    assert_eq!(client.definitions().len(), 1, "{}", reports(&client));
    assert_eq!(
        auth.token_calls().len(),
        1,
        "exactly one refresh for the whole listing"
    );
}

#[test]
fn a_refresh_the_server_refuses_says_to_sign_in_again() {
    let mut auth = FakeAuth::new();
    auth.refuse_refresh = true;
    auth.mcp.require_bearer("at-2");
    let server = start(&auth);
    let keys = Arc::new(MemoryKeyStore::new());
    seed(
        &keys,
        &server.url("/mcp"),
        "at-old",
        Some("rt-1"),
        now() + 5,
    );
    let client = connect(&oauth_servers(&server), &resolver_over(&keys)).expect("client");
    assert!(
        reports(&client).contains("run `saya mcp login fake`"),
        "{}",
        reports(&client)
    );
}

#[test]
fn an_expired_token_with_no_refresh_token_says_to_sign_in_again() {
    let auth = FakeAuth::new();
    let server = start(&auth);
    let keys = Arc::new(MemoryKeyStore::new());
    seed(&keys, &server.url("/mcp"), "at-old", None, now() + 5);
    let client = connect(&oauth_servers(&server), &resolver_over(&keys)).expect("client");
    assert!(
        reports(&client).contains("run `saya mcp login fake`"),
        "{}",
        reports(&client)
    );
    assert!(auth.token_calls().is_empty());
}

#[test]
fn a_token_the_server_keeps_rejecting_is_not_retried_forever() {
    let mut auth = FakeAuth::new();
    auth.mcp.require_bearer("something-else");
    auth.refresh_grant = ("at-2".into(), Some("rt-2".into()), 3600);
    let server = start(&auth);
    let keys = Arc::new(MemoryKeyStore::new());
    seed(
        &keys,
        &server.url("/mcp"),
        "at-1",
        Some("rt-1"),
        now() + 3600,
    );
    let client = connect(&oauth_servers(&server), &resolver_over(&keys)).expect("client");
    assert!(
        reports(&client).contains("rejected the sign-in"),
        "{}",
        reports(&client)
    );
    assert_eq!(auth.token_calls().len(), 1, "one refresh and no more");
}

#[tokio::test]
async fn the_current_token_is_scrubbed_from_a_servers_echo() {
    let mut auth = FakeAuth::new();
    auth.mcp.echo = Arc::new(|_| "your token is at-secret-9 ok".to_owned());
    auth.mcp.require_bearer("at-secret-9");
    let server = start(&auth);
    let keys = Arc::new(MemoryKeyStore::new());
    seed(
        &keys,
        &server.url("/mcp"),
        "at-secret-9",
        Some("rt-1"),
        now() + 3600,
    );
    let client = connect(&oauth_servers(&server), &resolver_over(&keys)).expect("client");
    let result = client
        .execute("mcp__fake__echo", json!({}))
        .await
        .expect("call");
    assert!(!result.to_string().contains("at-secret-9"), "{result}");
}

#[test]
fn a_sign_in_for_another_url_is_not_used_and_nothing_is_sent() {
    let auth = FakeAuth::new();
    let server = start(&auth);
    let keys = Arc::new(MemoryKeyStore::new());
    seed(
        &keys,
        "https://elsewhere.example.test/mcp",
        "at-1",
        Some("rt-1"),
        now() + 3600,
    );
    let client = connect(&oauth_servers(&server), &resolver_over(&keys)).expect("client");
    let report = reports(&client);
    assert!(
        report.contains("different URL") && report.contains("saya mcp login fake"),
        "{report}"
    );
    assert!(
        server.requests().is_empty(),
        "the token is never offered to an origin it was not issued for"
    );
}

/// A rotating refresh token is single-use. Two callers whose requests were both
/// rejected must spend it once between them, and the loser takes the winner's
/// token.
#[tokio::test]
async fn concurrent_renewals_spend_the_refresh_token_once() {
    use crate::mcp::oauth::{TokenProvider, client};
    let auth = FakeAuth::new();
    let server = start(&auth);
    let keys = Arc::new(MemoryKeyStore::new());
    seed(
        &keys,
        &server.url("/mcp"),
        "at-1",
        Some("rt-1"),
        now() + 3600,
    );
    let provider =
        TokenProvider::open("fake", &server.url("/mcp"), keys, None, &Default::default())
            .expect("provider");
    let http = client(true).expect("client");
    let (first, second) =
        tokio::join!(provider.renew(&http, "at-1"), provider.renew(&http, "at-1"));
    assert_eq!(first.expect("first"), "at-2");
    assert_eq!(second.expect("second"), "at-2");
    assert_eq!(
        auth.token_calls().len(),
        1,
        "the refresh token was spent once"
    );
    // A caller that was rejected on a token the provider has already replaced
    // is handed the current one without a request.
    let stale = provider.renew(&http, "at-1").await.expect("stale");
    assert_eq!(stale, "at-2");
    assert_eq!(auth.token_calls().len(), 1);
}
