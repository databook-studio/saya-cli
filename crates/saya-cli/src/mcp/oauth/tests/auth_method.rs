//! The token endpoint's client authentication follows the server's metadata:
//! Basic when it is listed (the RFC default), the body when only that is, and
//! nothing for a public client. The login exchange and the refresh agree, and
//! the secret is never printed or stored.

use std::sync::Arc;

use saya_config::{KeyStore, MemoryKeyStore};

use super::fake_auth::{Browser, FakeAuth, ScriptedBrowser};
use super::flow::start;
use super::static_client::{SECRET, basic, resolver, sign_in, static_servers};
use crate::mcp::client::remote::tests::harness::{connect, reports};

fn field(form: &[(String, String)], name: &str) -> Option<String> {
    form.iter()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.clone())
}

async fn login_with(
    methods: Option<Vec<&'static str>>,
    secret: bool,
) -> (FakeAuth, Arc<MemoryKeyStore>, String, Result<(), String>) {
    let mut auth = FakeAuth::new();
    auth.registration = false;
    auth.auth_methods = methods;
    let server = start(&auth);
    let keys = Arc::new(MemoryKeyStore::new());
    let browser = ScriptedBrowser::new(Browser::Approve, &auth);
    let (outcome, printed) =
        sign_in(&static_servers(&server, secret), &resolver(&keys), &browser).await;
    (auth, keys, printed, outcome)
}

#[tokio::test]
async fn both_methods_listed_prefers_basic() {
    let (auth, _, _, outcome) = login_with(
        Some(vec!["client_secret_post", "client_secret_basic"]),
        true,
    )
    .await;
    outcome.expect("login");
    assert_eq!(
        auth.token_authorizations(),
        vec![Some(basic("static-id", SECRET))]
    );
    assert_eq!(field(&auth.token_calls()[0], "client_secret"), None);
}

#[tokio::test]
async fn only_post_listed_sends_the_secret_in_the_body_and_remembers_it() {
    let (auth, keys, printed, outcome) = login_with(Some(vec!["client_secret_post"]), true).await;
    outcome.expect("login");
    assert_eq!(auth.token_authorizations(), vec![None]);
    let form = &auth.token_calls()[0];
    assert_eq!(field(form, "client_secret").as_deref(), Some(SECRET));
    assert_eq!(field(form, "client_id").as_deref(), Some("static-id"));
    let meta = keys.get("mcp-oauth:fake:meta").expect("record");
    assert!(meta.contains("\"token_auth\":\"post\""), "{meta}");
    assert!(!meta.contains(SECRET) && !printed.contains(SECRET));
}

#[tokio::test]
async fn no_metadata_field_keeps_basic() {
    let (auth, _, _, outcome) = login_with(None, true).await;
    outcome.expect("login");
    assert_eq!(
        auth.token_authorizations(),
        vec![Some(basic("static-id", SECRET))]
    );
}

#[tokio::test]
async fn a_public_client_sends_no_secret_whatever_is_listed() {
    let (auth, _, _, outcome) = login_with(Some(vec!["none"]), false).await;
    outcome.expect("login");
    assert_eq!(auth.token_authorizations(), vec![None]);
    assert_eq!(field(&auth.token_calls()[0], "client_secret"), None);
}

#[tokio::test]
async fn a_secret_with_no_method_saya_can_use_stops_before_any_token_request() {
    let (auth, _, printed, outcome) = login_with(Some(vec!["private_key_jwt"]), true).await;
    let error = outcome.expect_err("no usable client authentication");
    assert!(error.contains("client_secret_basic"), "{error}");
    assert!(!error.contains(SECRET) && !printed.contains(SECRET));
    assert!(auth.token_calls().is_empty(), "nothing was sent");
}

#[test]
fn a_refresh_uses_the_method_the_login_chose() {
    let mut auth = FakeAuth::new();
    auth.registration = false;
    auth.mcp.require_bearer("at-2");
    let server = start(&auth);
    let keys = Arc::new(MemoryKeyStore::new());
    let resource = server.url("/mcp");
    keys.set("mcp-oauth:fake:access", "at-old").expect("set");
    keys.set("mcp-oauth:fake:refresh", "rt-1").expect("set");
    keys.set(
        "mcp-oauth:fake:meta",
        &serde_json::json!({
            "resource": resource,
            "client_id": "static-id",
            "token_endpoint": resource.replace("/mcp", "/token"),
            "token_auth": "post",
            "expires_at": 1,
        })
        .to_string(),
    )
    .expect("set");
    let client = connect(&static_servers(&server, true), &resolver(&keys)).expect("client");
    assert_eq!(client.definitions().len(), 1, "{}", reports(&client));
    assert_eq!(auth.token_authorizations(), vec![None]);
    let form = &auth.token_calls()[0];
    assert_eq!(field(form, "grant_type").as_deref(), Some("refresh_token"));
    assert_eq!(field(form, "client_secret").as_deref(), Some(SECRET));
}
