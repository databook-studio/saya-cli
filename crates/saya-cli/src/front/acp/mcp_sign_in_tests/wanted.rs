//! Finding out that a server wants a sign-in: the test of one that is not set
//! to sign in says so, by a word a host can read, and does nothing about it.
//! What the server says of itself is untrusted.

use super::*;
use crate::mcp::client::remote::tests::fake::{Body, Reply};

const TEST: &str = "_saya/mcp/test";

/// A server that takes no request without `token`.
fn locked(change: impl FnOnce(&mut FakeAuth)) -> FakeAuth {
    let mut auth = FakeAuth::new();
    auth.mcp.require_bearer("token");
    change(&mut auth);
    auth
}

fn without_sign_in(desk: &Desk, more: &str) {
    let text = format!(
        "[mcp_servers.fake]\nurl = \"{}\"\nstartup_timeout_ms = 20000\n{more}",
        desk.server.url("/mcp")
    );
    desk.rig.write_config("config.toml", &text);
}

async fn tested(desk: &Desk) -> Value {
    let (_, answer) = run(desk.settings(), async |client: &mut Client| {
        let params = asked(client, "fake").await;
        client.call(TEST, params).await
    })
    .await;
    answer["result"].clone()
}

#[tokio::test]
async fn a_server_that_offers_sign_in_is_told_from_one_that_wants_a_key() {
    let flood = || Reply {
        status: 200,
        headers: Vec::new(),
        body: Body::Endless(vec![b' '; 4096]),
    };
    let nothing = || Reply::status(404);
    let lies = |auth: &mut FakeAuth| auth.prm_resource = Some("https://other.example.test/".into());
    let evil = |auth: &mut FakeAuth| {
        auth.no_prm = true;
        auth.authorization_endpoint = Some("http://evil.example.test/".into());
    };
    let cases: [(&str, FakeAuth, &str); 6] = [
        ("says where to sign in", locked(|_| {}), "sign-in"),
        (
            "is its own sign-in",
            locked(|auth| auth.no_prm = true),
            "sign-in",
        ),
        (
            "says nothing of sign-in",
            locked(|auth| auth.instead = Some(("/.well-known", nothing))),
            "key",
        ),
        (
            "answers without an end",
            locked(|auth| auth.instead = Some(("/.well-known", flood))),
            "key",
        ),
        ("speaks for another server", locked(lies), "key"),
        ("sends the browser somewhere unsafe", locked(evil), "key"),
    ];
    for (at, (label, auth, needs)) in cases.into_iter().enumerate() {
        let desk = Desk::new(&format!("wanted-{at}"), auth, Browser::Approve);
        without_sign_in(&desk, "");
        let result = tested(&desk).await;
        assert_eq!(result["ok"], false, "{label}: {result}");
        assert_eq!(result["needs"], needs, "{label}: {result}");
        // Found out by asking that server only: nothing registered or opened.
        let seen = desk.server.requests();
        let paths: Vec<&str> = seen.iter().map(|r| r.path.as_str()).collect();
        assert!(!paths.contains(&"/register"), "{label}: {paths:?}");
        assert!(
            desk.browser.url().is_none() && !desk.stored("fake"),
            "{label}"
        );
    }
}

#[tokio::test]
async fn a_key_that_was_given_and_refused_is_not_a_wish_for_a_sign_in() {
    let desk = Desk::new("wanted-key", locked(|_| {}), Browser::Approve);
    desk.keys
        .set("mcp.fake.auth", "wrong-key-0123456789")
        .unwrap();
    without_sign_in(
        &desk,
        "headers = { Authorization = { keyring = \"mcp.fake.auth\" } }\n",
    );
    let result = tested(&desk).await;
    assert_eq!(result["needs"], "key", "{result}");
    let said = result["error"].as_str().unwrap();
    assert!(said.contains("refused the key"), "{said}");
    assert!(!result.to_string().contains("wrong-key"), "{result}");
}

#[tokio::test]
async fn a_server_set_to_sign_in_says_that_is_what_is_missing() {
    let desk = Desk::new("wanted-set", locked(|_| {}), Browser::Approve);
    let result = tested(&desk).await;
    assert_eq!(result["needs"], "sign-in", "{result}");
}

#[tokio::test]
async fn any_other_failure_needs_nothing() {
    let desk = Desk::new("wanted-other", FakeAuth::new(), Browser::Approve);
    let text = "[mcp_servers.fake]\ncommand = '/no/such/server'\n";
    desk.rig.write_config("config.toml", text);
    let result = tested(&desk).await;
    assert_eq!(result["ok"], false, "{result}");
    assert!(result.get("needs").is_none(), "{result}");
}

#[tokio::test]
async fn a_sign_in_without_registration_says_a_client_id_is_needed() {
    let mut auth = FakeAuth::new();
    auth.registration = false;
    let desk = Desk::new("wanted-client", auth, Browser::Approve);
    run(desk.settings(), async |client: &mut Client| {
        let params = asked(client, "fake").await;
        let answer = client.call(SIGN_IN, params).await;
        assert_eq!(answer["result"]["needs"], "client-id", "{answer}");
    })
    .await;
}
