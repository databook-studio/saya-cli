//! A whole sign-in, from discovery to a session that uses the token.

use std::sync::Arc;
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use saya_config::{KeyStore, MapSecretResolver, MemoryKeyStore, ResolvedMcpServers};
use sha2::{Digest, Sha256};

use super::fake_auth::{Browser, FakeAuth, ScriptedBrowser, param};
use crate::mcp::client::remote::tests::fake::FakeServer;
use crate::mcp::client::remote::tests::harness::{connect, reports, servers};
use crate::mcp::oauth::{Terminal, login, sign_out};

pub(super) fn start(auth: &FakeAuth) -> FakeServer {
    let auth = auth.clone();
    FakeServer::start(move |request| auth.reply(request))
}

pub(super) fn oauth_servers(server: &FakeServer) -> ResolvedMcpServers {
    servers(&format!(
        "url = \"{}\"\nauth = \"oauth\"\nstartup_timeout_ms = 20000\ncall_timeout_ms = 20000",
        server.url("/mcp")
    ))
}

pub(super) fn resolver_over(keys: &Arc<MemoryKeyStore>) -> MapSecretResolver {
    MapSecretResolver::new([]).with_key_store(Arc::clone(keys) as Arc<dyn KeyStore>)
}

async fn sign_in(
    servers: &ResolvedMcpServers,
    keys: &Arc<MemoryKeyStore>,
    browser: &ScriptedBrowser,
) -> (Result<(), String>, String) {
    sign_in_with(servers, Arc::clone(keys) as Arc<dyn KeyStore>, browser).await
}

/// A terminal over `resolver` whose person goes on and whose configuration
/// stays as it is.
pub(super) fn terminal<'a>(
    resolver: &'a MapSecretResolver,
    browser: &'a ScriptedBrowser,
) -> Terminal<'a> {
    Terminal {
        resolver,
        opener: browser,
        wait: Duration::from_secs(10),
        goes_on: &|| true,
        still: &|_| true,
    }
}

pub(super) async fn sign_in_with(
    servers: &ResolvedMcpServers,
    keys: Arc<dyn KeyStore>,
    browser: &ScriptedBrowser,
) -> (Result<(), String>, String) {
    let mut out = Vec::new();
    let resolver = MapSecretResolver::new([]).with_key_store(keys);
    let outcome = login(servers, "fake", &terminal(&resolver, browser), &mut out).await;
    (outcome, String::from_utf8_lossy(&out).into_owned())
}

#[tokio::test]
async fn login_discovers_registers_exchanges_and_stores_then_a_session_uses_the_token() {
    let auth = FakeAuth::new();
    auth.mcp.require_bearer("at-1");
    let server = start(&auth);
    let servers = oauth_servers(&server);
    let keys = Arc::new(MemoryKeyStore::new());
    let browser = ScriptedBrowser::new(Browser::Approve, &auth);

    let (outcome, printed) = sign_in(&servers, &keys, &browser).await;
    outcome.expect("login succeeds");

    // The authorization request.
    let url = browser.url().expect("the browser was opened");
    assert_eq!(url.path(), "/authorize");
    assert_eq!(param(&url, "response_type").as_deref(), Some("code"));
    assert_eq!(param(&url, "client_id").as_deref(), Some("client-abc"));
    assert_eq!(
        param(&url, "code_challenge_method").as_deref(),
        Some("S256")
    );
    assert_eq!(param(&url, "resource"), Some(server.url("/mcp")));
    let redirect = param(&url, "redirect_uri").expect("redirect");
    assert!(
        redirect.starts_with("http://127.0.0.1:") && redirect.ends_with("/callback"),
        "{redirect}"
    );
    let state = param(&url, "state").expect("state");
    assert!(
        state.len() >= 32,
        "state is long enough to be unguessable: {state}"
    );

    // The code exchange proves possession of the verifier.
    let calls = auth.token_calls();
    assert_eq!(calls.len(), 1);
    let field = |name: &str| {
        calls[0]
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.clone())
    };
    let verifier = field("code_verifier").expect("verifier sent on exchange");
    assert_eq!(
        URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes())),
        param(&url, "code_challenge").expect("challenge")
    );
    assert_eq!(field("redirect_uri").as_deref(), Some(redirect.as_str()));
    assert_eq!(field("client_id").as_deref(), Some("client-abc"));

    // Nothing secret was printed; tokens live only in the key store.
    assert!(!printed.contains("at-1") && !printed.contains("rt-1") && !printed.contains(&verifier));
    assert!(printed.contains("Signed in to fake"), "{printed}");
    assert_eq!(keys.get("mcp-oauth:fake:access").as_deref(), Ok("at-1"));
    assert_eq!(keys.get("mcp-oauth:fake:refresh").as_deref(), Ok("rt-1"));
    let meta = keys.get("mcp-oauth:fake:meta").expect("record");
    assert!(!meta.contains("at-1") && !meta.contains("rt-1"), "{meta}");

    // A session now carries the token to the server's origin.
    let client = connect(&servers, &resolver_over(&keys)).expect("a client");
    assert_eq!(client.definitions().len(), 1, "{}", reports(&client));
    assert!(
        server
            .requests()
            .iter()
            .filter(|r| r.path == "/mcp")
            .any(|r| r.header("authorization") == Some("Bearer at-1"))
    );
}

#[tokio::test]
async fn a_state_mismatch_ends_the_login_and_stores_nothing() {
    let auth = FakeAuth::new();
    let server = start(&auth);
    let keys = Arc::new(MemoryKeyStore::new());
    let browser = ScriptedBrowser::new(Browser::WrongState, &auth);
    let (outcome, _) = sign_in(&oauth_servers(&server), &keys, &browser).await;
    let error = outcome.expect_err("a forged redirect is refused");
    assert!(error.contains("state mismatch"), "{error}");
    assert!(
        auth.token_calls().is_empty(),
        "no code is exchanged for a forged redirect"
    );
    assert!(keys.get("mcp-oauth:fake:meta").is_err());
}

#[tokio::test]
async fn a_refusal_in_the_browser_is_reported_and_stores_nothing() {
    let auth = FakeAuth::new();
    let server = start(&auth);
    let keys = Arc::new(MemoryKeyStore::new());
    let browser = ScriptedBrowser::new(Browser::Deny, &auth);
    let (outcome, _) = sign_in(&oauth_servers(&server), &keys, &browser).await;
    assert!(outcome.expect_err("denied").contains("access_denied"));
    assert!(auth.token_calls().is_empty());
    assert!(keys.get("mcp-oauth:fake:access").is_err());
}

#[tokio::test]
async fn nobody_answering_times_out() {
    let auth = FakeAuth::new();
    let server = start(&auth);
    let keys = Arc::new(MemoryKeyStore::new());
    let browser = ScriptedBrowser::new(Browser::Nothing, &auth);
    let mut out = Vec::new();
    let resolver = resolver_over(&keys);
    let mut terminal = terminal(&resolver, &browser);
    terminal.wait = Duration::from_millis(300);
    let outcome = login(&oauth_servers(&server), "fake", &terminal, &mut out).await;
    assert!(outcome.expect_err("times out").contains("timed out"));
}

#[tokio::test]
async fn a_server_offering_no_registration_is_refused_plainly() {
    let mut auth = FakeAuth::new();
    auth.registration = false;
    let server = start(&auth);
    let keys = Arc::new(MemoryKeyStore::new());
    let browser = ScriptedBrowser::new(Browser::Approve, &auth);
    let (outcome, _) = sign_in(&oauth_servers(&server), &keys, &browser).await;
    assert!(
        outcome
            .expect_err("no client id")
            .contains("client registration")
    );
    assert!(
        browser.url().is_none(),
        "the browser is never opened without a client id"
    );
}

#[tokio::test]
async fn login_and_logout_only_apply_to_oauth_remote_servers() {
    let auth = FakeAuth::new();
    let server = start(&auth);
    let keys = Arc::new(MemoryKeyStore::new());
    let browser = ScriptedBrowser::new(Browser::Approve, &auth);
    let plain = servers(&format!("url = \"{}\"", server.url("/mcp")));
    let (outcome, _) = sign_in(&plain, &keys, &browser).await;
    assert!(outcome.expect_err("no auth").contains("auth = \"oauth\""));
    let stdio = servers("command = \"prog\"");
    let (outcome, _) = sign_in(&stdio, &keys, &browser).await;
    assert!(outcome.expect_err("stdio").contains("local program"));
    let mut out = Vec::new();
    let unknown = sign_out(
        &oauth_servers(&server),
        "ghost",
        keys as Arc<dyn KeyStore>,
        &mut out,
    );
    assert!(unknown.expect_err("unknown").contains("ghost"));
}

#[tokio::test]
async fn logout_removes_every_entry_and_the_session_then_asks_to_sign_in() {
    let auth = FakeAuth::new();
    auth.mcp.require_bearer("at-1");
    let server = start(&auth);
    let servers = oauth_servers(&server);
    let keys = Arc::new(MemoryKeyStore::new());
    let browser = ScriptedBrowser::new(Browser::Approve, &auth);
    sign_in(&servers, &keys, &browser).await.0.expect("login");

    let mut out = Vec::new();
    sign_out(
        &servers,
        "fake",
        Arc::clone(&keys) as Arc<dyn KeyStore>,
        &mut out,
    )
    .expect("logout");
    assert!(String::from_utf8_lossy(&out).contains("Signed out of fake"));
    for part in ["meta", "access", "refresh"] {
        assert!(
            keys.get(&format!("mcp-oauth:fake:{part}")).is_err(),
            "{part} remains"
        );
    }
    let mut again = Vec::new();
    sign_out(
        &servers,
        "fake",
        Arc::clone(&keys) as Arc<dyn KeyStore>,
        &mut again,
    )
    .expect("idempotent");
    assert!(String::from_utf8_lossy(&again).contains("no stored sign-in"));

    let client = connect(&servers, &resolver_over(&keys)).expect("a client");
    assert!(
        reports(&client).contains("saya mcp login fake"),
        "{}",
        reports(&client)
    );
}

#[test]
fn a_session_with_no_sign_in_says_how_to_sign_in() {
    let auth = FakeAuth::new();
    let server = start(&auth);
    let keys = Arc::new(MemoryKeyStore::new());
    let client = connect(&oauth_servers(&server), &resolver_over(&keys)).expect("a client");
    assert!(
        reports(&client).contains("run `saya mcp login fake`"),
        "{}",
        reports(&client)
    );
    assert!(
        server.requests().is_empty(),
        "nothing is sent without a token"
    );
}

#[tokio::test]
async fn an_answer_of_another_issuer_ends_the_login_and_its_code_goes_nowhere() {
    let auth = FakeAuth::new();
    let server = start(&auth);
    let keys = Arc::new(MemoryKeyStore::new());
    let issuer = Browser::ApproveAs("https%3A%2F%2Flogin.provider.example");
    let browser = ScriptedBrowser::new(issuer, &auth);
    let (outcome, _) = sign_in(&oauth_servers(&server), &keys, &browser).await;
    let error = outcome.expect_err("another issuer");
    assert!(error.contains("issuer mismatch"), "{error}");
    assert!(!error.contains("login.provider.example"), "{error}");
    assert!(auth.token_calls().is_empty());
    assert!(keys.get("mcp-oauth:fake:access").is_err());
}
