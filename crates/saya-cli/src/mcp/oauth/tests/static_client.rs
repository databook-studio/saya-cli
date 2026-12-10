//! A pre-registered client: no registration request, the secret (when there
//! is one) only on token requests and never printed or stored.

use std::sync::Arc;
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use saya_config::{KeyStore, MapSecretResolver, MemoryKeyStore, ResolvedMcpServers};

use super::fake_auth::{Browser, FakeAuth, ScriptedBrowser, param};
use super::flow::{resolver_over, start};
use crate::mcp::client::remote::tests::fake::FakeServer;
use crate::mcp::client::remote::tests::harness::{connect, reports, servers};
use crate::mcp::oauth::login;

pub(super) const SECRET: &str = "s3cret-value-0123";

pub(super) fn static_servers(server: &FakeServer, secret: bool) -> ResolvedMcpServers {
    let secret = if secret {
        "oauth_client_secret = { env = \"FAKE_CLIENT_SECRET\" }\n"
    } else {
        ""
    };
    servers(&format!(
        "url = \"{}\"\nauth = \"oauth\"\noauth_client_id = \"static-id\"\n{secret}\
         startup_timeout_ms = 20000\ncall_timeout_ms = 20000",
        server.url("/mcp")
    ))
}

pub(super) fn resolver(keys: &Arc<MemoryKeyStore>) -> MapSecretResolver {
    MapSecretResolver::new([("FAKE_CLIENT_SECRET".to_owned(), SECRET.to_owned())])
        .with_key_store(Arc::clone(keys) as Arc<dyn KeyStore>)
}

pub(super) fn basic(id: &str, secret: &str) -> String {
    format!("Basic {}", STANDARD.encode(format!("{id}:{secret}")))
}

pub(super) async fn sign_in(
    servers: &ResolvedMcpServers,
    resolver: &MapSecretResolver,
    browser: &ScriptedBrowser,
) -> (Result<(), String>, String) {
    let mut out = Vec::new();
    let outcome = login(
        servers,
        "fake",
        resolver,
        browser,
        Duration::from_secs(10),
        &mut out,
    )
    .await;
    (outcome, String::from_utf8_lossy(&out).into_owned())
}

#[tokio::test]
async fn a_static_client_skips_registration_and_authenticates_the_exchange() {
    let mut auth = FakeAuth::new();
    auth.registration = false;
    let server = start(&auth);
    let keys = Arc::new(MemoryKeyStore::new());
    let browser = ScriptedBrowser::new(Browser::Approve, &auth);
    let (outcome, printed) =
        sign_in(&static_servers(&server, true), &resolver(&keys), &browser).await;
    outcome.expect("login succeeds without a registration endpoint");

    let url = browser.url().expect("browser opened");
    assert_eq!(param(&url, "client_id").as_deref(), Some("static-id"));
    assert!(
        server.requests().iter().all(|r| r.path != "/register"),
        "no registration request is made"
    );
    assert_eq!(
        auth.token_authorizations(),
        vec![Some(basic("static-id", SECRET))]
    );
    let meta = keys.get("mcp-oauth:fake:meta").expect("record");
    assert!(meta.contains("static-id"), "{meta}");
    assert!(!printed.contains(SECRET) && !meta.contains(SECRET));
    for part in ["access", "refresh"] {
        let stored = keys.get(&format!("mcp-oauth:fake:{part}")).expect("entry");
        assert!(!stored.contains(SECRET));
    }
}

#[tokio::test]
async fn a_static_public_client_sends_no_secret() {
    let mut auth = FakeAuth::new();
    auth.registration = false;
    let server = start(&auth);
    let keys = Arc::new(MemoryKeyStore::new());
    let browser = ScriptedBrowser::new(Browser::Approve, &auth);
    let (outcome, _) = sign_in(&static_servers(&server, false), &resolver(&keys), &browser).await;
    outcome.expect("login");
    assert_eq!(auth.token_authorizations(), vec![None]);
    let form = &auth.token_calls()[0];
    assert!(
        form.iter()
            .any(|(k, v)| k == "client_id" && v == "static-id")
    );
}

#[tokio::test]
async fn an_unresolvable_secret_reference_stops_before_the_browser() {
    let mut auth = FakeAuth::new();
    auth.registration = false;
    let server = start(&auth);
    let keys = Arc::new(MemoryKeyStore::new());
    let browser = ScriptedBrowser::new(Browser::Approve, &auth);
    let empty = resolver_over(&keys);
    let (outcome, _) = sign_in(&static_servers(&server, true), &empty, &browser).await;
    let error = outcome.expect_err("the reference cannot be resolved");
    assert!(error.contains("oauth_client_secret"), "{error}");
    assert!(browser.url().is_none());
}

#[test]
fn a_refresh_authenticates_with_the_same_secret() {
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
            "expires_at": 1,
        })
        .to_string(),
    )
    .expect("set");
    let client = connect(&static_servers(&server, true), &resolver(&keys)).expect("client");
    assert_eq!(client.definitions().len(), 1, "{}", reports(&client));
    assert_eq!(
        auth.token_authorizations(),
        vec![Some(basic("static-id", SECRET))]
    );
}
