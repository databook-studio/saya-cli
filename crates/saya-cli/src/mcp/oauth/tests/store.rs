//! The key store holds a sign-in in pieces, and a half is no sign-in.

use std::sync::Arc;

use saya_config::{KeyStore, MemoryKeyStore};

use crate::mcp::oauth::store::{Registration, TokenSet, TokenStore};
use crate::mcp::oauth::token::parse_tokens;

fn registration() -> Registration {
    Registration {
        resource: "https://mcp.example.test/mcp".into(),
        client_id: "c".into(),
        token_endpoint: "https://auth.example.test/token".into(),
        token_auth: Default::default(),
    }
}

fn tokens() -> TokenSet {
    TokenSet {
        access_token: "a".repeat(3000),
        refresh_token: Some("r".repeat(3000)),
        expires_at: Some(42),
    }
}

#[test]
fn a_sign_in_round_trips_in_separate_entries() {
    let keys = Arc::new(MemoryKeyStore::new());
    let store = TokenStore::new(Arc::clone(&keys) as Arc<dyn KeyStore>, "srv");
    store
        .save(&registration(), &tokens(), &|| true)
        .expect("save");
    let (loaded, set) = store.load().expect("load").expect("present");
    assert_eq!(loaded, registration());
    assert!(set == tokens());
    let meta = keys.get("mcp-oauth:srv:meta").expect("meta");
    assert!(
        meta.len() < 400,
        "the record carries no token, so it stays small: {}",
        meta.len()
    );
}

#[test]
fn a_missing_access_token_or_record_reads_as_no_sign_in() {
    let keys = Arc::new(MemoryKeyStore::new());
    let store = TokenStore::new(Arc::clone(&keys) as Arc<dyn KeyStore>, "srv");
    assert!(store.load().expect("empty").is_none());
    store
        .save(&registration(), &tokens(), &|| true)
        .expect("save");
    keys.delete("mcp-oauth:srv:access").expect("delete");
    assert!(store.load().expect("half").is_none());
}

#[test]
fn a_new_save_without_a_refresh_token_clears_the_old_one() {
    let keys = Arc::new(MemoryKeyStore::new());
    let store = TokenStore::new(Arc::clone(&keys) as Arc<dyn KeyStore>, "srv");
    store
        .save(&registration(), &tokens(), &|| true)
        .expect("save");
    let mut without = tokens();
    without.refresh_token = None;
    store
        .save(&registration(), &without, &|| true)
        .expect("save");
    assert!(
        store
            .load()
            .expect("load")
            .expect("some")
            .1
            .refresh_token
            .is_none()
    );
}

#[test]
fn servers_do_not_share_entries() {
    let keys: Arc<dyn KeyStore> = Arc::new(MemoryKeyStore::new());
    TokenStore::new(Arc::clone(&keys), "one")
        .save(&registration(), &tokens(), &|| true)
        .expect("save");
    assert!(TokenStore::new(keys, "two").load().expect("load").is_none());
}

#[test]
fn an_unavailable_store_is_an_error_not_a_silent_loss() {
    let keys: Arc<dyn KeyStore> = Arc::new(MemoryKeyStore::unavailable());
    let error = TokenStore::new(keys, "srv")
        .save(&registration(), &tokens(), &|| true)
        .expect_err("no store");
    assert!(error.to_string().contains("no OS key store"), "{error}");
}

#[test]
fn token_responses_are_read_totally() {
    let ok = br#"{"access_token":"abc","token_type":"bearer","expires_in":10,"refresh_token":"r"}"#;
    let set = parse_tokens(ok, None, 100).expect("ok");
    assert_eq!(set.expires_at, Some(110));
    let kept = parse_tokens(
        br#"{"access_token":"b","token_type":"Bearer"}"#,
        Some("old"),
        0,
    )
    .expect("ok");
    assert_eq!(
        kept.refresh_token.as_deref(),
        Some("old"),
        "a refresh that does not rotate keeps the token"
    );
    let huge = parse_tokens(
        br#"{"access_token":"b","token_type":"Bearer","expires_in":18446744073709551615}"#,
        None,
        5,
    )
    .expect("ok");
    assert_eq!(
        huge.expires_at,
        Some(5 + 365 * 24 * 3600),
        "a lifetime is clamped"
    );
    for hostile in [
        &b""[..],
        b"[]",
        b"{}",
        br#"{"access_token":"has space","token_type":"Bearer"}"#,
        br#"{"access_token":"bad\nheader","token_type":"Bearer"}"#,
        br#"{"access_token":"x","token_type":"mac"}"#,
        br#"{"access_token":"x"}"#,
        br#"{"access_token":"","token_type":"Bearer"}"#,
        br#"{"access_token":"x","token_type":"Bearer","refresh_token":5}"#,
        br#"{"access_token":5,"token_type":"Bearer"}"#,
    ] {
        assert!(
            parse_tokens(hostile, None, 0).is_err(),
            "{}",
            String::from_utf8_lossy(hostile)
        );
    }
}
