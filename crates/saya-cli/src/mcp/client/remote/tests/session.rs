//! A session the server forgot: one fresh `initialize`, one retry, no loop.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use saya_agent::ToolExecutor;
use serde_json::json;

use super::fake::FakeServer;
use super::fake::{Recorded, Reply};
use super::harness::{FakeMcp, connect, reports, resolver, servers};

#[derive(Default)]
struct State {
    generation: AtomicUsize,
    /// How many `tools/call` requests still get a `404`.
    forget: AtomicUsize,
    sessionless: AtomicBool,
}

fn serve(state: &Arc<State>) -> FakeServer {
    let mcp = FakeMcp::new();
    let state = Arc::clone(state);
    FakeServer::start(move |request: &Recorded| {
        let method = request.json()["method"]
            .as_str()
            .unwrap_or_default()
            .to_owned();
        let sessionless = state.sessionless.load(Ordering::SeqCst);
        if method == "initialize" {
            let generation = state.generation.fetch_add(1, Ordering::SeqCst) + 1;
            let reply = mcp.reply(request);
            return if sessionless {
                reply
            } else {
                reply.with("Mcp-Session-Id", &format!("sess-{generation}"))
            };
        }
        let current = format!("sess-{}", state.generation.load(Ordering::SeqCst));
        let forgotten = method == "tools/call" && take_one(&state.forget);
        if forgotten || (!sessionless && request.header("mcp-session-id") != Some(&current)) {
            return Reply::status(404);
        }
        mcp.reply(request)
    })
}

/// Decrements `counter` when it is above zero; true when it did. A plain
/// compare-exchange loop, which builds on the minimum supported Rust.
fn take_one(counter: &AtomicUsize) -> bool {
    let mut seen = counter.load(Ordering::SeqCst);
    while let Some(next) = seen.checked_sub(1) {
        match counter.compare_exchange(seen, next, Ordering::SeqCst, Ordering::SeqCst) {
            Ok(_) => return true,
            Err(actual) => seen = actual,
        }
    }
    false
}

fn count(server: &FakeServer, method: &str) -> usize {
    server
        .requests()
        .iter()
        .filter(|r| r.json()["method"] == method)
        .count()
}

fn config(server: &FakeServer) -> String {
    format!(
        "url = \"{}\"\nstartup_timeout_ms = 20000\ncall_timeout_ms = 20000",
        server.url("/mcp")
    )
}

#[tokio::test]
async fn a_forgotten_session_is_reinitialised_once_and_the_call_retried() {
    let state = Arc::new(State::default());
    state.forget.store(1, Ordering::SeqCst);
    let server = serve(&state);
    let client = connect(&servers(&config(&server)), &resolver(&[])).expect("a client");
    assert_eq!(reports(&client), "");
    let result = client
        .execute("mcp__fake__echo", json!({ "text": "again" }))
        .await
        .expect("the retry succeeds");
    assert!(
        result["content"]
            .as_str()
            .unwrap_or_default()
            .contains("again")
    );
    assert_eq!(count(&server, "initialize"), 2);
    assert_eq!(count(&server, "notifications/initialized"), 2);
    let calls: Vec<Recorded> = server
        .requests()
        .into_iter()
        .filter(|r| r.json()["method"] == "tools/call")
        .collect();
    assert_eq!(calls.len(), 2);
    assert_eq!(calls[0].header("mcp-session-id"), Some("sess-1"));
    assert_eq!(calls[1].header("mcp-session-id"), Some("sess-2"));
}

#[tokio::test]
async fn the_reinitialise_is_a_fresh_request_with_a_new_id_and_no_session() {
    let state = Arc::new(State::default());
    state.forget.store(1, Ordering::SeqCst);
    let server = serve(&state);
    let client = connect(&servers(&config(&server)), &resolver(&[])).expect("a client");
    client
        .execute("mcp__fake__echo", json!({ "text": "again" }))
        .await
        .expect("the retry succeeds");
    let initializes: Vec<Recorded> = server
        .requests()
        .into_iter()
        .filter(|r| r.json()["method"] == "initialize")
        .collect();
    assert_eq!(initializes.len(), 2);
    let (first, second) = (initializes[0].json(), initializes[1].json());
    assert!(first["id"].is_u64() && second["id"].is_u64());
    assert_ne!(first["id"], second["id"], "a new request, a new id");
    assert_eq!(initializes[1].header("mcp-session-id"), None);
    for key in ["protocolVersion", "capabilities", "clientInfo"] {
        assert_eq!(first["params"][key], second["params"][key], "{key}");
    }
}

#[tokio::test]
async fn a_second_404_is_an_error_and_never_a_loop() {
    let state = Arc::new(State::default());
    state.forget.store(5, Ordering::SeqCst);
    let server = serve(&state);
    let client = connect(&servers(&config(&server)), &resolver(&[])).expect("a client");
    let error = client
        .execute("mcp__fake__echo", json!({ "text": "x" }))
        .await
        .expect_err("two 404s in a row end the call");
    assert!(error.to_string().contains("404"), "{error}");
    assert_eq!(count(&server, "tools/call"), 2, "one retry, no more");
    assert_eq!(
        count(&server, "initialize"),
        2,
        "one re-initialise, no more"
    );
}

#[tokio::test]
async fn a_404_for_a_request_with_no_session_is_not_retried() {
    let state = Arc::new(State::default());
    state.sessionless.store(true, Ordering::SeqCst);
    state.forget.store(1, Ordering::SeqCst);
    let server = serve(&state);
    let client = connect(&servers(&config(&server)), &resolver(&[])).expect("a client");
    let error = client
        .execute("mcp__fake__echo", json!({ "text": "x" }))
        .await
        .expect_err("a 404 with no session id is the server's answer");
    assert!(error.to_string().contains("404"), "{error}");
    assert_eq!(count(&server, "tools/call"), 1);
    assert_eq!(count(&server, "initialize"), 1);
}
