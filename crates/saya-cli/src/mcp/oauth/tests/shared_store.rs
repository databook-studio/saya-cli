//! One key store, several holders: another process acts while one is in the
//! middle of its own steps.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use saya_config::{KeyStore, KeyStoreError, MemoryKeyStore, Turn};

use super::fake_auth::{Browser, FakeAuth, ScriptedBrowser};
use super::flow::{oauth_servers, sign_in_with, start};
use super::refresh::{now, seed};
use crate::mcp::oauth::store::{Registration, TokenSet, TokenStore};
use crate::mcp::oauth::{SignIn, SignInFlag, TokenProvider, client, logout, sign_in_status};

type Act = Box<dyn FnOnce(Arc<dyn KeyStore>) + Send>;

/// A key store where someone else acts just before the first write of a token.
/// They get a moment to finish; where they have to wait for their turn, they
/// finish afterwards.
struct Between {
    inner: Arc<MemoryKeyStore>,
    act: Mutex<Option<Act>>,
    other: Mutex<Option<std::thread::JoinHandle<()>>>,
}

impl Between {
    fn new(
        inner: &Arc<MemoryKeyStore>,
        act: impl FnOnce(Arc<dyn KeyStore>) + Send + 'static,
    ) -> Arc<Self> {
        Arc::new(Self {
            inner: Arc::clone(inner),
            act: Mutex::new(Some(Box::new(act))),
            other: Mutex::default(),
        })
    }

    /// Waits until the other one is done too.
    fn settle(&self) {
        let other = self.other.lock().unwrap().take();
        other.expect("the other one acted").join().unwrap();
    }
}

impl KeyStore for Between {
    fn get(&self, name: &str) -> Result<String, KeyStoreError> {
        self.inner.get(name)
    }

    fn set(&self, name: &str, value: &str) -> Result<(), KeyStoreError> {
        let act = name
            .ends_with(":access")
            .then(|| self.act.lock().unwrap().take());
        if let Some(act) = act.flatten() {
            let store = Arc::clone(&self.inner) as Arc<dyn KeyStore>;
            let other = std::thread::spawn(move || act(store));
            let limit = std::time::Instant::now() + Duration::from_millis(400);
            while !other.is_finished() && std::time::Instant::now() < limit {
                std::thread::sleep(Duration::from_millis(5));
            }
            *self.other.lock().unwrap() = Some(other);
        }
        self.inner.set(name, value)
    }

    fn delete(&self, name: &str) -> Result<(), KeyStoreError> {
        self.inner.delete(name)
    }

    fn turn(&self, wait: Duration) -> Result<Turn, KeyStoreError> {
        self.inner.turn(wait)
    }
}

fn person(resource: &str, who: &str) -> (Registration, TokenSet) {
    let registration = Registration {
        resource: resource.to_owned(),
        client_id: format!("client-{who}"),
        token_endpoint: resource.replace("/mcp", "/token"),
        token_auth: Default::default(),
    };
    let tokens = TokenSet {
        access_token: format!("at-{who}"),
        refresh_token: Some(format!("rt-{who}")),
        expires_at: Some(now() + 3600),
    };
    (registration, tokens)
}

fn status(keys: &Arc<MemoryKeyStore>, url: &str) -> SignIn {
    sign_in_status("fake", url, Arc::clone(keys) as Arc<dyn KeyStore>)
}

/// Renews a sign-in while someone else does `act`.
async fn renewed_while(
    act: impl FnOnce(Arc<dyn KeyStore>, String) + Send + 'static,
) -> (Arc<MemoryKeyStore>, String) {
    let auth = FakeAuth::new();
    let server = start(&auth);
    let url = server.url("/mcp");
    let keys = Arc::new(MemoryKeyStore::new());
    seed(&keys, &url, "at-X", Some("rt-X"), now() + 1);
    let at = url.clone();
    let shared = Between::new(&keys, move |store| act(store, at));
    let store = Arc::clone(&shared) as Arc<dyn KeyStore>;
    let open = TokenProvider::open("fake", &url, store, None, &SignInFlag::default());
    let http = client(true).expect("client");
    let _ = open.expect("provider").access_token(&http).await;
    shared.settle();
    (keys, url)
}

#[tokio::test]
async fn a_sign_out_during_a_renewal_stays_signed_out() {
    let (keys, url) = renewed_while(|store, _| {
        assert!(logout("fake", store).expect("signs out"));
    })
    .await;
    assert_eq!(status(&keys, &url), SignIn::SignedOut);
    assert!(keys.get("mcp-oauth:fake:access").is_err());
}

#[tokio::test]
async fn another_persons_sign_in_during_a_renewal_stays_theirs() {
    let (keys, url) = renewed_while(|store, url| {
        let (registration, tokens) = person(&url, "Y");
        let store = TokenStore::new(store, "fake");
        store
            .save(&registration, &tokens, &|| true)
            .expect("signs in");
    })
    .await;
    assert_eq!(status(&keys, &url), SignIn::SignedIn);
    for (part, value) in [("access", "at-Y"), ("refresh", "rt-Y")] {
        assert_eq!(
            keys.get(&format!("mcp-oauth:fake:{part}")).as_deref(),
            Ok(value)
        );
    }
}

/// A key store that refuses to write the entry `1`, and to read the note of
/// ended sign-ins.
struct Refuses(Arc<MemoryKeyStore>, &'static str);

impl KeyStore for Refuses {
    fn get(&self, name: &str) -> Result<String, KeyStoreError> {
        if name.ends_with(":ended") {
            return Err(KeyStoreError::Failed("locked"));
        }
        self.0.get(name)
    }

    fn set(&self, name: &str, value: &str) -> Result<(), KeyStoreError> {
        if name.ends_with(self.1) {
            return Err(KeyStoreError::Failed("locked"));
        }
        self.0.set(name, value)
    }

    fn delete(&self, name: &str) -> Result<(), KeyStoreError> {
        self.0.delete(name)
    }

    fn turn(&self, wait: Duration) -> Result<Turn, KeyStoreError> {
        self.0.turn(wait)
    }
}

#[tokio::test]
async fn a_sign_in_that_could_not_be_stored_leaves_nothing_usable() {
    const OLD: &str = "https://old.example.test/mcp";
    for refused in [":access", ":refresh", ":meta"] {
        let auth = FakeAuth::new();
        let server = start(&auth);
        let keys = Arc::new(MemoryKeyStore::new());
        seed(&keys, OLD, "token-of-old", Some("rt-old"), now() + 3600);
        // An older version left it: its record names no tokens.
        let store = Arc::new(Refuses(Arc::clone(&keys), refused)) as Arc<dyn KeyStore>;
        let browser = ScriptedBrowser::new(Browser::Approve, &auth);
        let (outcome, _) = sign_in_with(&oauth_servers(&server), store, &browser).await;
        assert!(outcome.expect_err("not stored").contains("locked"));
        for url in [OLD, &server.url("/mcp")] {
            assert_eq!(status(&keys, url), SignIn::SignedOut, "{refused}: {url}");
            let store = Arc::clone(&keys) as Arc<dyn KeyStore>;
            let open = TokenProvider::open("fake", url, store, None, &SignInFlag::default());
            assert!(open.is_err(), "{refused}: a token would go to {url}");
        }
    }
}

fn signed_in(keys: &Arc<MemoryKeyStore>) -> TokenStore {
    TokenStore::new(Arc::clone(keys) as Arc<dyn KeyStore>, "fake")
}

/// What a version that writes no digest leaves when it renews `who`.
fn older_version_writes(keys: &MemoryKeyStore, url: &str, who: &str) {
    let (registration, tokens) = person(url, who);
    keys.set("mcp-oauth:fake:access", &tokens.access_token)
        .unwrap();
    let refresh = tokens.refresh_token.as_deref().unwrap();
    keys.set("mcp-oauth:fake:refresh", refresh).unwrap();
    let mut meta = serde_json::to_value(&registration).unwrap();
    meta["expires_at"] = tokens.expires_at.into();
    keys.set("mcp-oauth:fake:meta", &meta.to_string()).unwrap();
}

#[test]
fn an_older_versions_renewal_brings_back_no_sign_in_that_was_ended() {
    const URL: &str = "https://mcp.example.test/mcp";
    let keys = Arc::new(MemoryKeyStore::new());
    let store = signed_in(&keys);
    let save = |who: &str| {
        let (registration, tokens) = person(URL, who);
        store.save(&registration, &tokens, &|| true).expect("saves");
    };
    // Its own sign-in and renewals count.
    older_version_writes(&keys, URL, "X");
    assert_eq!(status(&keys, URL), SignIn::SignedIn);
    assert!(store.delete().expect("signs out"));
    older_version_writes(&keys, URL, "X");
    assert_eq!(status(&keys, URL), SignIn::SignedOut);

    save("X");
    assert_eq!(status(&keys, URL), SignIn::SignedIn, "signed in again");
    save("Y");
    older_version_writes(&keys, URL, "X");
    assert_eq!(status(&keys, URL), SignIn::SignedOut, "not X in place of Y");
    older_version_writes(&keys, URL, "Z");
    assert_eq!(status(&keys, URL), SignIn::SignedIn, "a new one of its own");
}

#[test]
fn tokens_beside_another_record_are_no_sign_in() {
    const URL: &str = "https://mcp.example.test/mcp";
    for part in ["access", "refresh"] {
        let keys = Arc::new(MemoryKeyStore::new());
        let (registration, tokens) = person(URL, "X");
        let saved = signed_in(&keys).save(&registration, &tokens, &|| true);
        saved.expect("saves");
        keys.set(&format!("mcp-oauth:fake:{part}"), "of-another")
            .unwrap();
        assert_eq!(status(&keys, URL), SignIn::SignedOut, "{part}");
    }
}

#[test]
fn a_record_that_names_this_computer_for_a_server_elsewhere_is_not_used() {
    let keys = Arc::new(MemoryKeyStore::new());
    let url = "https://mcp.example.test/mcp";
    let (mut registration, tokens) = person(url, "X");
    registration.token_endpoint = "http://127.0.0.1:11434/api/pull".into();
    let saved = signed_in(&keys).save(&registration, &tokens, &|| true);
    saved.expect("saves");
    assert_eq!(status(&keys, url), SignIn::SignedOut);
}

#[test]
fn an_older_versions_sign_in_is_not_taken_on_trust() {
    const URL: &str = "https://mcp.example.test/mcp";
    let keys = Arc::new(MemoryKeyStore::new());
    older_version_writes(&keys, URL, "X");
    let store = Arc::new(Refuses(keys, "")) as Arc<dyn KeyStore>;
    assert_eq!(sign_in_status("fake", URL, store), SignIn::Unknown);
}
