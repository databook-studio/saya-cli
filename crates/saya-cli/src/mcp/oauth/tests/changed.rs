//! The stored sign-in changing under a session that is open: signed in to
//! again, signed out of, or refused by the server for good.

use std::sync::Arc;

use saya_config::{KeyStore, MemoryKeyStore};

use super::fake_auth::FakeAuth;
use super::flow::start;
use super::refresh::{now, seed};
use crate::mcp::oauth::{SignIn, SignInFlag, TokenProvider, client, sign_in_status};

fn provider(keys: &Arc<MemoryKeyStore>, resource: &str, flag: &SignInFlag) -> TokenProvider {
    let store = Arc::clone(keys) as Arc<dyn KeyStore>;
    TokenProvider::open("fake", resource, store, None, flag).expect("provider")
}

#[tokio::test]
async fn a_new_sign_in_is_taken_up_without_spending_anything() {
    let auth = FakeAuth::new();
    let server = start(&auth);
    let (url, keys) = (server.url("/mcp"), Arc::new(MemoryKeyStore::new()));
    seed(&keys, &url, "at-old", Some("rt-old"), now() + 3600);
    let open = provider(&keys, &url, &SignInFlag::default());
    seed(&keys, &url, "at-new", Some("rt-new"), now() + 3600);
    let http = client(true).expect("client");
    assert_eq!(open.renew(&http, "at-old").await.expect("new"), "at-new");
    assert!(auth.token_calls().is_empty());
    // One already about to end is refreshed with its own refresh token.
    seed(&keys, &url, "at-short", Some("rt-short"), now() + 1);
    assert_eq!(open.renew(&http, "at-new").await.expect("newer"), "at-2");
    assert!(auth.token_calls()[0].contains(&("refresh_token".into(), "rt-short".into())));
}

#[tokio::test]
async fn a_sign_out_is_not_undone_by_a_session_still_open() {
    let auth = FakeAuth::new();
    let server = start(&auth);
    let (url, keys) = (server.url("/mcp"), Arc::new(MemoryKeyStore::new()));
    seed(&keys, &url, "at-1", Some("rt-1"), now() + 3600);
    let flag = SignInFlag::default();
    let open = provider(&keys, &url, &flag);
    for part in ["meta", "access", "refresh"] {
        keys.delete(&format!("mcp-oauth:fake:{part}"))
            .expect("delete");
    }
    let http = client(true).expect("client");
    let why = open.renew(&http, "at-1").await.expect_err("signed out");
    assert!(why.to_string().contains("not signed in"), "{why}");
    assert!(flag.needed() && auth.token_calls().is_empty());
    assert!(keys.get("mcp-oauth:fake:access").is_err());
}

#[tokio::test]
async fn a_refresh_the_server_refuses_leaves_a_sign_in_that_says_it_ended() {
    let mut auth = FakeAuth::new();
    auth.refuse_refresh = true;
    let server = start(&auth);
    let (url, keys) = (server.url("/mcp"), Arc::new(MemoryKeyStore::new()));
    seed(&keys, &url, "at-1", Some("rt-1"), now() + 3600);
    let flag = SignInFlag::default();
    let open = provider(&keys, &url, &flag);
    let http = client(true).expect("client");
    assert!(!flag.needed());
    assert!(open.renew(&http, "at-1").await.is_err());
    assert!(flag.needed());
    let store = Arc::clone(&keys) as Arc<dyn KeyStore>;
    let state = sign_in_status("fake", &url, store);
    assert_eq!(state, SignIn::Expired { refreshable: false });
    // Signing in again clears it for the session that is open.
    seed(&keys, &url, "at-9", Some("rt-9"), now() + 3600);
    assert_eq!(open.renew(&http, "at-1").await.expect("again"), "at-9");
    assert!(!flag.needed());
}
