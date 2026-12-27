//! Signing in to a saved MCP server over the protocol, against a scripted
//! authorization server on this computer. No browser starts and no real key
//! store is touched.

use std::sync::Arc;
use std::time::{Duration, Instant};

use saya_config::{KeyStore, MemoryKeyStore};
use serde_json::{Value, json};

use super::fixture::Rig;
use super::server::Settings;
use super::setup_tests::real;
use super::test_client::{Client, run};
use crate::mcp::client::remote::tests::fake::FakeServer;
use crate::mcp::client::remote::tests::harness;
use crate::mcp::oauth::tests::fake_auth::{Browser, FakeAuth, ScriptedBrowser, get};

#[path = "mcp_sign_in_tests/ending.rs"]
mod ending;
#[path = "mcp_sign_in_tests/looked_up.rs"]
mod looked_up;
#[path = "mcp_sign_in_tests/refused.rs"]
mod refused;
#[path = "mcp_sign_in_tests/saved.rs"]
mod saved;
#[path = "mcp_sign_in_tests/wanted.rs"]
mod wanted;

pub(super) const LIST: &str = "_saya/mcp/list";
pub(super) const LOOK_UP: &str = "_saya/mcp/lookUpSignIn";
pub(super) const SIGN_IN: &str = "_saya/mcp/signIn";
const CANCEL: &str = "_saya/mcp/cancelSignIn";
const ADDRESS: &str = "_saya/mcp/signInAddress";
const SIGN_OUT: &str = "_saya/mcp/signOut";

/// One person's computer: a server that wants sign-in, saved as `fake`.
pub(super) struct Desk {
    pub(super) rig: Rig,
    pub(super) keys: Arc<MemoryKeyStore>,
    pub(super) server: FakeServer,
    pub(super) browser: ScriptedBrowser,
    pub(super) auth: FakeAuth,
}

pub(super) fn entry(name: &str, server: &FakeServer) -> String {
    format!(
        "[mcp_servers.{name}]\nurl = \"{}\"\nauth = \"oauth\"\n\
         startup_timeout_ms = 20000\ncall_timeout_ms = 20000\n",
        server.url("/mcp")
    )
}

impl Desk {
    pub(super) fn new(label: &str, auth: FakeAuth, behaviour: Browser) -> Self {
        let rig = Rig::new(label, vec![]);
        let answers = auth.clone();
        let server = FakeServer::start(move |request| answers.reply(request));
        rig.write_config(
            "config.toml",
            &format!(
                "[ai]\nprovider = \"ollama\"\nmodel = \"m\"\n{}",
                entry("fake", &server)
            ),
        );
        Self {
            rig,
            keys: Arc::new(MemoryKeyStore::new()),
            server,
            browser: ScriptedBrowser::new(behaviour, &auth),
            auth,
        }
    }

    pub(super) fn settings(&self) -> Settings {
        let mut settings = real(&self.rig, &[], &self.keys);
        settings.sign_in.opener = Arc::new(self.browser.clone());
        settings
    }

    /// The `mcpServers` rows of a chat opened now. Its servers are connected
    /// here and not through a session, which reads the computer's key store.
    async fn chat(&self) -> Vec<Value> {
        let settings = self.settings();
        let runtime = (settings.runtime)(&settings.config_home).unwrap();
        let resolver = crate::mcp::manage::resolver(&runtime, &settings.keys);
        let connected = tokio::task::spawn_blocking(move || {
            let servers = &runtime.resolved.mcp_servers;
            harness::connect(servers, &resolver).expect("a client")
        });
        let status = connected.await.unwrap().status();
        status.iter().map(super::mcp::row).collect()
    }

    /// Whether anything of a sign-in to `name` is in the key store.
    pub(super) fn stored(&self, name: &str) -> bool {
        ["meta", "access", "refresh"]
            .iter()
            .any(|part| self.keys.get(&format!("mcp-oauth:{name}:{part}")).is_ok())
    }

    /// Waits until the server has been asked for `path`.
    async fn reached(&self, path: &str) {
        self.until(|| {
            self.server
                .requests()
                .iter()
                .any(|r| r.path.starts_with(path))
        })
        .await;
    }

    async fn until(&self, met: impl Fn() -> bool) {
        let limit = Instant::now() + Duration::from_secs(20);
        while !met() {
            assert!(Instant::now() < limit, "never happened");
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    }

    /// The loopback port the sign-in under way listens on, and its `state`.
    async fn waiting(&self) -> (u16, String) {
        self.until(|| self.browser.url().is_some()).await;
        let url = self.browser.url().unwrap();
        let of = |name: &str| {
            let mut pairs = url.query_pairs();
            pairs.find(|(key, _)| key == name).unwrap().1.into_owned()
        };
        let redirect = url::Url::parse(&of("redirect_uri")).unwrap();
        (redirect.port().unwrap(), of("state"))
    }
}

/// The browser answering the sign-in; what the listener said to it.
async fn answer(port: u16, state: &str) -> String {
    let target = format!("/callback?code=the-code&state={state}");
    let host = format!("127.0.0.1:{port}");
    tokio::task::spawn_blocking(move || get(port, &target, &host))
        .await
        .unwrap()
}

pub(super) async fn row(client: &mut Client, name: &str) -> Value {
    let listed = client.call(LIST, json!({})).await;
    let rows = listed["result"]["servers"].as_array().unwrap();
    let found = rows.iter().find(|row| row["name"] == name);
    found.unwrap_or_else(|| panic!("{listed}")).clone()
}

pub(super) async fn asked(client: &mut Client, name: &str) -> Value {
    let row = row(client, name).await;
    json!({"name": name, "digest": row["digest"]})
}

/// What a sign-in to `name` is asked for with, once it was looked up.
pub(super) async fn found(client: &mut Client, name: &str) -> Value {
    let mut params = asked(client, name).await;
    let looked = client.call(LOOK_UP, params.clone()).await;
    assert_eq!(looked["result"]["ok"], true, "{looked}");
    params["lookUpId"] = looked["result"]["lookUpId"].clone();
    params
}

#[tokio::test]
async fn a_client_is_told_sign_in_is_offered_and_for_how_long() {
    let (_, answer) = run(super::test_client::bare_settings(), async |client| {
        client.initialize().await
    })
    .await;
    let mcp = &answer["result"]["agentCapabilities"]["_meta"]["saya"]["mcp"];
    assert_eq!(mcp["signIn"], json!({"version": 1, "seconds": 300}));
}

#[tokio::test]
async fn a_sign_in_is_listed_used_by_new_chats_and_forgotten_by_sign_out() {
    let desk = Desk::new("signin-whole", FakeAuth::new(), Browser::Approve);
    desk.auth.mcp.require_bearer("at-1");
    run(desk.settings(), async |client: &mut Client| {
        client.initialize().await;
        assert_eq!(row(client, "fake").await["signInState"], "needed");
        let params = found(client, "fake").await;
        let answer = client.call(SIGN_IN, params).await;
        assert_eq!(answer["result"], json!({"ok": true}), "{answer}");
        assert_eq!(row(client, "fake").await["signInState"], "signed-in");

        let chat = desk.chat().await;
        assert_eq!(chat[0]["status"], "connected", "{chat:?}");
        assert!(chat[0].get("needsSignIn").is_none(), "{chat:?}");

        let name = json!({"name": "fake"});
        let out = client.call(SIGN_OUT, name.clone()).await;
        assert_eq!(out["result"], json!({"signedOut": true}), "{out}");
        let again = client.call(SIGN_OUT, name).await;
        assert_eq!(again["result"], json!({"signedOut": false}), "{again}");
        assert_eq!(row(client, "fake").await["signInState"], "needed");
    })
    .await;
    assert!(!desk.stored("fake"));
}

#[tokio::test]
async fn a_chat_says_which_server_wants_a_sign_in() {
    let desk = Desk::new("signin-chat", FakeAuth::new(), Browser::Nothing);
    let more = "[mcp_servers.broken]\ncommand = '/no/such/server'\n";
    desk.rig.append_config("config.toml", more);
    let chat = desk.chat().await;
    let of = |name: &str| chat.iter().find(|row| row["name"] == name).unwrap();
    assert_eq!(of("fake")["status"], "failed", "{chat:?}");
    assert_eq!(of("fake")["needsSignIn"], true, "{chat:?}");
    assert_eq!(of("broken")["status"], "failed", "{chat:?}");
    assert!(of("broken").get("needsSignIn").is_none(), "{chat:?}");
}

#[tokio::test]
async fn other_requests_are_answered_while_a_sign_in_waits_and_no_frame_holds_a_secret() {
    let desk = Desk::new("signin-free", FakeAuth::new(), Browser::Nothing);
    let (_, log) = run(desk.settings(), async |client: &mut Client| {
        let params = found(client, "fake").await;
        let pending = client.begin(SIGN_IN, params.clone()).await;
        let (port, state) = desk.waiting().await;
        row(client, "fake").await;

        // One at a time for a server, and no sign-out under it.
        let second = client.call(SIGN_IN, params).await;
        assert_eq!(second["error"]["code"], -32001, "{second}");
        let out = client.call(SIGN_OUT, json!({"name": "fake"})).await;
        assert_eq!(out["error"]["code"], -32001, "{out}");

        let log = client.log.len();
        let address = client.call(ADDRESS, json!({"name": "fake"})).await;
        let opened = desk.browser.url().unwrap();
        assert_eq!(address["result"]["url"], opened.as_str(), "{address}");
        // The one answer that carries it, and only because it was asked for.
        client.log.truncate(log);

        assert!(answer(port, &state).await.contains("200 OK"));
        let done = client.finish(pending).await;
        assert_eq!(done["result"]["ok"], true, "{done}");
        let after = client.call(ADDRESS, json!({"name": "fake"})).await;
        assert_eq!(after["error"]["code"], -32002, "{after}");
        serde_json::to_string(&client.log).unwrap()
    })
    .await;
    let (_, state) = desk.waiting().await;
    let form = desk.auth.token_calls().remove(0);
    let verifier = form.iter().find(|(key, _)| key == "code_verifier");
    let verifier = verifier.unwrap().1.as_str();
    for secret in [&state, verifier, "the-code", "at-1", "rt-1", "client-abc"] {
        assert!(!log.contains(secret), "{secret} is in a frame: {log}");
    }
}

#[tokio::test]
async fn two_servers_at_one_address_are_signed_in_to_apart() {
    let desk = Desk::new("signin-two", FakeAuth::new(), Browser::Nothing);
    desk.rig
        .append_config("config.toml", &entry("other", &desk.server));
    run(desk.settings(), async |client: &mut Client| {
        let params = found(client, "fake").await;
        let first = client.begin(SIGN_IN, params).await;
        let (port, state) = desk.waiting().await;
        let params = found(client, "other").await;
        let second = client.begin(SIGN_IN, params).await;
        desk.until(|| {
            let url = desk.browser.url().unwrap();
            !url.as_str().contains(&state)
        })
        .await;
        // The browser's answer reaches the sign-in it was made for. Its proof is
        // the first sign-in's own, so the later one's is put back.
        let cancelled = client.call(CANCEL, json!({"name": "fake"})).await;
        assert_eq!(cancelled["result"]["cancelled"], true, "{cancelled}");
        assert_eq!(client.finish(first).await["result"]["reason"], "cancelled");
        assert_eq!(answer(port, &state).await, "", "nobody listens any more");
        let (port, state) = desk.waiting().await;
        answer(port, &state).await;
        assert_eq!(client.finish(second).await["result"]["ok"], true);
        assert_eq!(row(client, "fake").await["signInState"], "needed");
        assert_eq!(row(client, "other").await["signInState"], "signed-in");
    })
    .await;
    assert!(!desk.stored("fake") && desk.stored("other"));
}
