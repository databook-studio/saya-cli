//! What a remote server may not do: be slow, be large, or send a client's
//! credentials somewhere else.

use std::time::{Duration, Instant};

use super::fake::{Body, FakeServer, Reply};
use super::harness::{FakeMcp, connect, reports, resolver, servers};
use crate::mcp::client::bounds::{MAX_FRAME_BYTES, MAX_REMOTE_REQUEST_BYTES};

fn config(url: &str, extra: &str) -> String {
    format!("url = \"{url}\"\nstartup_timeout_ms = 20000\ncall_timeout_ms = 20000\n{extra}")
}

/// A server that handles `initialize` and then misbehaves in `tools/list`.
fn misbehaving(on_list: impl Fn() -> Reply + Send + Sync + 'static) -> FakeServer {
    let mcp = FakeMcp::new();
    FakeServer::start(move |request| {
        if request.json()["method"] == "tools/list" {
            on_list()
        } else {
            mcp.reply(request)
        }
    })
}

#[test]
fn a_server_that_never_answers_is_cut_off_at_the_timeout() {
    let server = misbehaving(|| Reply {
        status: 200,
        headers: vec![("Content-Type".into(), "application/json".into())],
        body: Body::Hang,
    });
    let started = Instant::now();
    let client = connect(
        &servers(&format!(
            "url = \"{}\"\nstartup_timeout_ms = 700",
            server.url("/mcp")
        )),
        &resolver(&[]),
    )
    .expect("a client");
    let report = reports(&client);
    assert!(report.contains("did not answer within 700 ms"), "{report}");
    assert!(
        started.elapsed() < Duration::from_secs(10),
        "{:?}",
        started.elapsed()
    );
}

#[test]
fn a_json_frame_over_the_frame_bound_is_refused() {
    let server = misbehaving(|| Reply {
        status: 200,
        headers: vec![("Content-Type".into(), "application/json".into())],
        body: Body::Bytes(vec![b' '; MAX_FRAME_BYTES + 1024]),
    });
    let client =
        connect(&servers(&config(&server.url("/mcp"), "")), &resolver(&[])).expect("client");
    assert!(
        reports(&client).contains("longer than"),
        "{}",
        reports(&client)
    );
}

/// No `Content-Length` to check up front: the bound has to hold as the body
/// arrives.
#[test]
fn a_json_frame_of_unstated_length_is_cut_off_as_it_arrives() {
    let server = misbehaving(|| {
        let chunk = vec![b' '; 256 * 1024];
        Reply {
            status: 200,
            headers: vec![("Content-Type".into(), "application/json".into())],
            body: Body::Pieces(vec![
                (Duration::ZERO, chunk.clone());
                MAX_FRAME_BYTES / chunk.len() + 2
            ]),
        }
    });
    let client =
        connect(&servers(&config(&server.url("/mcp"), "")), &resolver(&[])).expect("client");
    assert!(
        reports(&client).contains("longer than"),
        "{}",
        reports(&client)
    );
}

#[test]
fn a_stream_event_over_the_frame_bound_is_refused() {
    let server = misbehaving(|| {
        let mut event = b"data: ".to_vec();
        event.extend(vec![b'a'; MAX_FRAME_BYTES + 1024]);
        event.extend(b"\n\n");
        Reply::sse(vec![(Duration::ZERO, event)])
    });
    let client =
        connect(&servers(&config(&server.url("/mcp"), "")), &resolver(&[])).expect("client");
    assert!(
        reports(&client).contains("longer than"),
        "{}",
        reports(&client)
    );
}

#[test]
fn a_stream_of_nothing_but_other_messages_is_cut_off() {
    let server = misbehaving(|| Reply {
        status: 200,
        headers: vec![("Content-Type".into(), "text/event-stream".into())],
        body: Body::Endless(b"data: {\"jsonrpc\":\"2.0\",\"method\":\"x\"}\n\n".repeat(2000)),
    });
    let client =
        connect(&servers(&config(&server.url("/mcp"), "")), &resolver(&[])).expect("client");
    assert!(
        reports(&client).contains("only other messages"),
        "{}",
        reports(&client)
    );
}

#[test]
fn an_endless_stream_is_cut_off_at_the_total_bound() {
    // Comments are not events, so only the byte total can stop this one.
    let server = misbehaving(|| Reply {
        status: 200,
        headers: vec![("Content-Type".into(), "text/event-stream".into())],
        body: Body::Endless(b": keepalive keepalive keepalive keepalive\n".repeat(2000)),
    });
    let started = Instant::now();
    let client =
        connect(&servers(&config(&server.url("/mcp"), "")), &resolver(&[])).expect("client");
    let report = reports(&client);
    assert!(report.contains("response was longer than"), "{report}");
    assert!(started.elapsed() < Duration::from_secs(20));
}

#[test]
fn a_reply_to_a_different_request_is_not_accepted() {
    let server = misbehaving(|| {
        Reply::json(
            200,
            &serde_json::json!({ "jsonrpc": "2.0", "id": 9999, "result": { "tools": [] } }),
        )
    });
    let client =
        connect(&servers(&config(&server.url("/mcp"), "")), &resolver(&[])).expect("client");
    assert!(
        reports(&client).contains("no reply to this request"),
        "{}",
        reports(&client)
    );
}

#[test]
fn a_content_type_saya_does_not_read_is_refused() {
    let server = misbehaving(|| Reply {
        status: 200,
        headers: vec![("Content-Type".into(), "text/html".into())],
        body: Body::Bytes(b"<html>".to_vec()),
    });
    let client =
        connect(&servers(&config(&server.url("/mcp"), "")), &resolver(&[])).expect("client");
    assert!(
        reports(&client).contains("content type"),
        "{}",
        reports(&client)
    );
}

#[test]
fn an_oversized_request_is_refused_before_it_is_sent() {
    use crate::mcp::client::remote::RemoteTransport;
    use crate::mcp::client::transport::Transport;
    let mcp = FakeMcp::new();
    let server = FakeServer::start(move |request| mcp.reply(request));
    let table = servers(&config(&server.url("/mcp"), ""));
    let entry = &table.servers[0];
    let saya_config::McpTransport::Remote(remote) = entry.transport() else {
        panic!("remote");
    };
    let transport = RemoteTransport::connect(
        entry,
        remote,
        Vec::new(),
        &resolver(&[]),
        &Default::default(),
    )
    .expect("transport");
    let error = transport
        .exchange(
            &vec![b'x'; MAX_REMOTE_REQUEST_BYTES + 1],
            1,
            Duration::from_secs(2),
        )
        .expect_err("over the request bound");
    assert!(error.contains("longer than"), "{error}");
    assert!(
        server.requests().is_empty(),
        "nothing oversized reaches the wire"
    );
}

#[test]
fn a_redirect_to_another_origin_is_not_followed_and_carries_no_credentials() {
    let elsewhere = FakeServer::start(|_| Reply::status(200));
    let target = elsewhere.url("/stolen");
    let server = FakeServer::start(move |_| Reply::status(307).with("Location", &target));
    let client = connect(
        &servers(&config(
            &server.url("/mcp"),
            "headers = { X-Api-Key = { env = \"SAYA_T_KEY\" } }",
        )),
        &resolver(&[("SAYA_T_KEY", "key-value-1")]),
    )
    .expect("client");
    let report = reports(&client);
    assert!(report.contains("redirect"), "{report}");
    assert!(!report.contains("key-value-1"), "{report}");
    assert!(
        elsewhere.requests().is_empty(),
        "the other origin must never be contacted: {:?}",
        elsewhere.requests()
    );
}

#[test]
fn a_redirect_within_the_origin_is_followed() {
    let mcp = FakeMcp::new();
    let server = FakeServer::start(move |request| {
        if request.path == "/old" {
            Reply::status(307).with("Location", "/mcp")
        } else {
            mcp.reply(request)
        }
    });
    let client =
        connect(&servers(&config(&server.url("/old"), "")), &resolver(&[])).expect("client");
    assert_eq!(client.definitions().len(), 1, "{}", reports(&client));
}

#[test]
fn a_redirect_chain_is_cut_off() {
    let server = FakeServer::start(|_| Reply::status(307).with("Location", "/mcp"));
    let client =
        connect(&servers(&config(&server.url("/mcp"), "")), &resolver(&[])).expect("client");
    assert!(
        reports(&client).contains("redirect"),
        "{}",
        reports(&client)
    );
}
