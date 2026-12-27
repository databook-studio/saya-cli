//! One table of sign-ins run through both adapters, the editor's and the
//! terminal's: the same outcome, in the same words, storing the same.

use serde_json::Value;

use super::mcp_sign_in_tests::{Desk, LOOK_UP, SIGN_IN, asked};
use super::test_client::{Client, run};
use crate::mcp::auth_command;
use crate::mcp::client::remote::tests::fake::{Body, Reply};
use crate::mcp::oauth::tests::fake_auth::{Browser, FakeAuth};

struct Case {
    label: &'static str,
    server: fn(&mut FakeAuth),
    browser: Browser,
    /// What both say; empty where both sign in.
    refusal: &'static str,
    /// Whether the browser may have been opened.
    opens: bool,
}

fn flood() -> Reply {
    Reply {
        status: 200,
        headers: Vec::new(),
        body: Body::Endless(vec![b' '; 4096]),
    }
}

fn huge() -> Reply {
    Reply {
        status: 200,
        headers: Vec::new(),
        body: Body::Bytes(vec![b' '; 1024 * 1024]),
    }
}

const METADATA: &str = "/.well-known/oauth-authorization-server";
const RESOURCE: &str = "/.well-known/oauth-protected-resource";

fn cases() -> Vec<Case> {
    let before = |label, server, refusal| Case {
        label,
        server,
        browser: Browser::Approve,
        refusal,
        opens: false,
    };
    let after = |label, browser, refusal| Case {
        label,
        server: |_| {},
        browser,
        refusal,
        opens: true,
    };
    vec![
        after("approved", Browser::Approve, ""),
        after("wrong state", Browser::WrongState, "state mismatch"),
        after("denied", Browser::Deny, "access_denied"),
        before(
            "a sign-in page that is not https",
            |auth| auth.authorization_endpoint = Some("http://login.example.test/a".into()),
            "unusable authorization_endpoint",
        ),
        before(
            "a sign-in page that is a file",
            |auth| auth.authorization_endpoint = Some("file:///etc/passwd".into()),
            "unusable authorization_endpoint",
        ),
        before(
            "a token address that is not https",
            |auth| auth.token_endpoint = Some("http://login.example.test/t".into()),
            "unusable token_endpoint",
        ),
        before(
            "metadata without an end",
            |auth| auth.instead = Some((METADATA, flood)),
            "larger than SAYA reads",
        ),
        before(
            "resource metadata without an end",
            |auth| auth.instead = Some((RESOURCE, flood)),
            "larger than SAYA reads",
        ),
        before(
            "huge metadata",
            |auth| auth.instead = Some((METADATA, huge)),
            "larger than SAYA reads",
        ),
        before(
            "no registration",
            |auth| auth.registration = false,
            "offers no client registration",
        ),
    ]
}

fn desk(label: &str, case: &Case) -> Desk {
    let mut auth = FakeAuth::new();
    (case.server)(&mut auth);
    Desk::new(label, auth, case.browser)
}

async fn over_the_wire(desk: &Desk) -> Value {
    let (_, answer) = run(desk.settings(), async |client: &mut Client| {
        let mut params = asked(client, "fake").await;
        let looked = client.call(LOOK_UP, params.clone()).await;
        if looked["result"]["ok"] != true {
            return looked;
        }
        params["lookUpId"] = looked["result"]["lookUpId"].clone();
        client.call(SIGN_IN, params).await
    })
    .await;
    answer
}

async fn in_the_terminal(desk: &Desk) -> (Result<(), String>, String) {
    let settings = desk.settings();
    let runtime = (settings.runtime)(&settings.config_home).expect("loads");
    let mut said = Vec::new();
    let here = auth_command::Here {
        opener: &desk.browser,
        goes_on: &|| panic!("asked where everything is one host"),
        reload: &|| (settings.runtime)(&settings.config_home),
    };
    let outcome = auth_command::sign_in(&runtime, &settings.keys, &here, "fake", &mut said).await;
    (outcome, String::from_utf8(said).unwrap())
}

#[tokio::test]
async fn both_adapters_sign_in_and_refuse_alike() {
    for (at, case) in cases().iter().enumerate() {
        let label = case.label;
        let wired = desk(&format!("signin-both-w{at}"), case);
        let wire = over_the_wire(&wired).await;
        let typed = desk(&format!("signin-both-t{at}"), case);
        let (outcome, said) = in_the_terminal(&typed).await;
        for desk in [&wired, &typed] {
            assert_eq!(desk.browser.url().is_some(), case.opens, "{label}");
            assert_eq!(desk.stored("fake"), case.refusal.is_empty(), "{label}");
        }
        // The terminal prints the address, so that it can be opened by hand.
        assert_eq!(said.contains("/authorize?"), case.opens, "{label}: {said}");
        if case.refusal.is_empty() {
            assert_eq!(wire["result"]["ok"], true, "{label}: {wire}");
            assert_eq!(outcome, Ok(()), "{label}");
            continue;
        }
        let printed = outcome.expect_err(label);
        assert!(printed.contains(case.refusal), "{label}: {printed}");
        assert_eq!(wire["result"]["error"], printed.as_str(), "{label}: {wire}");
        assert_eq!(wire["result"]["reason"], "failed", "{label}: {wire}");
    }
}
