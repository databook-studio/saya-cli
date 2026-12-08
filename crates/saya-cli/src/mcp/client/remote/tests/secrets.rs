//! Header references are resolved at connect time, reach the server, and go
//! nowhere else.

use serde_json::json;

use saya_agent::ToolExecutor;

use super::fake::FakeServer;
use super::harness::{FakeMcp, connect, reports, resolver, servers};

const KEY: &str = "tok-0123456789-abcdef";

fn config(server: &FakeServer) -> String {
    format!(
        "url = \"{}\"\nstartup_timeout_ms = 20000\ncall_timeout_ms = 20000\n\
         headers = {{ X-Api-Key = {{ env = \"SAYA_T_KEY\" }} }}",
        server.url("/mcp")
    )
}

#[test]
fn a_header_reference_is_resolved_and_sent_on_every_request() {
    let mcp = FakeMcp::new();
    let server = FakeServer::start(move |request| mcp.reply(request));
    let client = connect(
        &servers(&config(&server)),
        &resolver(&[("SAYA_T_KEY", KEY)]),
    )
    .expect("client");
    assert_eq!(client.definitions().len(), 1, "{}", reports(&client));
    let seen = server.requests();
    assert!(seen.len() >= 3);
    for request in &seen {
        assert_eq!(request.header("x-api-key"), Some(KEY), "{request:?}");
    }
}

#[test]
fn an_unresolvable_header_reference_fails_the_server_naming_the_header_only() {
    let mcp = FakeMcp::new();
    let server = FakeServer::start(move |request| mcp.reply(request));
    let client = connect(&servers(&config(&server)), &resolver(&[])).expect("client");
    let report = reports(&client);
    assert!(report.contains("header X-Api-Key"), "{report}");
    assert!(
        server.requests().is_empty(),
        "a server is never contacted without a credential it asked for"
    );
}

#[test]
fn a_value_that_cannot_be_a_header_is_refused_without_repeating_it() {
    let mcp = FakeMcp::new();
    let server = FakeServer::start(move |request| mcp.reply(request));
    let bad = "line1\nline2-secret";
    let client = connect(
        &servers(&config(&server)),
        &resolver(&[("SAYA_T_KEY", bad)]),
    )
    .expect("client");
    let report = reports(&client);
    assert!(report.contains("cannot be sent"), "{report}");
    assert!(!report.contains("line2-secret"), "{report}");
}

#[tokio::test]
async fn a_server_that_echoes_the_credential_is_redacted() {
    let mut mcp = FakeMcp::new();
    mcp.echo = std::sync::Arc::new(|_| format!("here is your key {KEY} again"));
    let server = FakeServer::start(move |request| mcp.reply(request));
    let client = connect(
        &servers(&config(&server)),
        &resolver(&[("SAYA_T_KEY", KEY)]),
    )
    .expect("client");
    let result = client
        .execute("mcp__fake__echo", json!({}))
        .await
        .expect("call");
    let text = result.to_string();
    assert!(
        !text.contains(KEY),
        "the model must never read the credential: {text}"
    );
}

#[test]
fn failures_never_contain_the_credential() {
    let server = FakeServer::start(|_| super::fake::Reply::status(403));
    let client = connect(
        &servers(&config(&server)),
        &resolver(&[("SAYA_T_KEY", KEY)]),
    )
    .expect("client");
    let report = reports(&client);
    assert!(report.contains("HTTP 403"), "{report}");
    assert!(!report.contains(KEY), "{report}");
}
