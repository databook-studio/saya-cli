//! A remote server is listed and called like a stdio one: JSON or stream
//! answers, a session id kept, notifications accepted.

use saya_agent::ToolExecutor;
use serde_json::json;

use super::fake::FakeServer;
use super::harness::{FakeMcp, connect, reports, resolver, servers};

fn config(server: &FakeServer) -> String {
    format!(
        "url = \"{}\"\nstartup_timeout_ms = 20000\ncall_timeout_ms = 20000",
        server.url("/mcp")
    )
}

#[tokio::test]
async fn a_json_server_is_listed_and_called() {
    let mcp = FakeMcp::new();
    let server = FakeServer::start({
        let mcp = mcp.clone();
        move |request| mcp.reply(request)
    });
    let client = connect(&servers(&config(&server)), &resolver(&[])).expect("a client");
    assert_eq!(reports(&client), "", "no drops, no failures");
    let names: Vec<String> = client.definitions().into_iter().map(|d| d.name).collect();
    assert_eq!(
        names,
        ["mcp__fake__echo"],
        "remote tools join the same family"
    );
    let result = client
        .execute("mcp__fake__echo", json!({ "text": "hi" }))
        .await
        .expect("the call succeeds");
    assert_eq!(result["server"], "fake");
    assert!(
        result["content"]
            .as_str()
            .unwrap_or_default()
            .contains("hi"),
        "{result}"
    );

    let seen = server.requests();
    let first = &seen[0];
    assert_eq!(first.method, "POST");
    assert!(
        first
            .header("accept")
            .unwrap_or_default()
            .contains("text/event-stream")
    );
    assert_eq!(first.header("content-type"), Some("application/json"));
    assert_eq!(first.json()["params"]["protocolVersion"], "2025-06-18");
    let later = seen
        .iter()
        .find(|r| r.json()["method"] == "tools/list")
        .expect("listed");
    assert_eq!(
        later.header("mcp-protocol-version"),
        Some("2025-06-18"),
        "the negotiated revision rides on every request after initialize"
    );
    assert!(
        seen.iter()
            .any(|r| r.json()["method"] == "notifications/initialized"),
        "the initialized notification is sent and a 202 is accepted"
    );
}

#[tokio::test]
async fn a_stream_server_is_listed_and_called_and_other_messages_are_skipped() {
    let mut mcp = FakeMcp::new();
    mcp.sse = true;
    let server = FakeServer::start(move |request| mcp.reply(request));
    let client = connect(&servers(&config(&server)), &resolver(&[])).expect("a client");
    assert_eq!(reports(&client), "");
    let result = client
        .execute("mcp__fake__echo", json!({ "text": "streamed" }))
        .await
        .expect("a reply is found after a notification and a server request reusing the id");
    assert!(
        result["content"]
            .as_str()
            .unwrap_or_default()
            .contains("streamed"),
        "{result}"
    );
}

#[test]
fn the_session_id_is_kept_and_sent_after_initialize() {
    let mut mcp = FakeMcp::new();
    mcp.session_id = Some("sess-123".to_owned());
    let server = FakeServer::start(move |request| mcp.reply(request));
    let client = connect(&servers(&config(&server)), &resolver(&[])).expect("a client");
    assert_eq!(client.definitions().len(), 1, "{}", reports(&client));
    let seen = server.requests();
    assert_eq!(
        seen[0].header("mcp-session-id"),
        None,
        "initialize carries no session"
    );
    for later in &seen[1..] {
        assert_eq!(
            later.header("mcp-session-id"),
            Some("sess-123"),
            "{later:?}"
        );
    }
}

#[test]
fn a_session_id_that_is_not_plain_visible_text_is_not_kept() {
    let mut mcp = FakeMcp::new();
    mcp.session_id = Some("has space".to_owned());
    let server = FakeServer::start({
        let mcp = mcp.clone();
        move |request| {
            // Serve every method regardless of session so only the header is under test.
            let mut open = mcp.clone();
            open.session_id = None;
            let reply = open.reply(request);
            if request.json()["method"] == "initialize" {
                reply.with("Mcp-Session-Id", "has space")
            } else {
                reply
            }
        }
    });
    let client = connect(&servers(&config(&server)), &resolver(&[])).expect("a client");
    assert_eq!(client.definitions().len(), 1, "{}", reports(&client));
    assert!(
        server
            .requests()
            .iter()
            .all(|r| r.header("mcp-session-id").is_none())
    );
}

#[test]
fn loopback_localhost_is_reachable_over_plain_http() {
    let mcp = FakeMcp::new();
    let server = FakeServer::start(move |request| mcp.reply(request));
    let url = format!("http://localhost:{}/mcp", server.port());
    let client = connect(&servers(&format!("url = \"{url}\"")), &resolver(&[])).expect("a client");
    assert_eq!(client.definitions().len(), 1, "{}", reports(&client));
}

#[test]
fn an_unauthorised_server_without_sign_in_is_reported_without_echoing_anything() {
    let server = FakeServer::start(|_| super::fake::Reply::status(401));
    let client = connect(&servers(&config(&server)), &resolver(&[])).expect("a client");
    let report = reports(&client);
    assert!(
        report.contains("401") && report.contains("credentials"),
        "{report}"
    );
    assert!(client.definitions().is_empty());
}

#[test]
fn a_server_error_is_a_status_not_a_body() {
    let server = FakeServer::start(|_| {
        let mut reply = super::fake::Reply::status(500);
        reply.body = super::fake::Body::Bytes(b"internal secret-looking detail".to_vec());
        reply
    });
    let client = connect(&servers(&config(&server)), &resolver(&[])).expect("a client");
    let report = reports(&client);
    assert!(report.contains("HTTP 500"), "{report}");
    assert!(
        !report.contains("secret-looking"),
        "an error body is never repeated: {report}"
    );
}

#[test]
fn an_unreachable_server_is_reported_without_its_address_details() {
    let client = connect(
        &servers("url = \"http://127.0.0.1:1/mcp?token=in-the-query\"\nstartup_timeout_ms = 3000"),
        &resolver(&[]),
    )
    .expect("a client");
    let report = reports(&client);
    assert!(report.contains("could not connect"), "{report}");
    assert!(
        !report.contains("in-the-query"),
        "the URL's query is never printed: {report}"
    );
}
