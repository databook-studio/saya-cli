//! A chat's spending limit, against the scripted provider.
//!
//! Two facts, both read off a real REPL child:
//!
//! 1. a provider that reports a cost at the limit pauses the next turn before
//!    it sends a request, `/usage` states what was spent and the limit, and
//!    after the person raises it the chat goes on;
//! 2. a model whose cost is neither reported nor known never trips the limit:
//!    an unknown cost is not a cost of zero, and the chat and `/usage` say so.
//!
//! Memory is off in both rows, so no post-turn extraction adds a request the
//! script would have to answer.

#[cfg(unix)]
use std::{
    net::TcpListener,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

#[cfg(unix)]
use crate::session_question_budget::harness::{
    ScriptStep, spawn_child_with_config_extra, spawn_script_server, wait_for_stream,
    wait_for_stream_count,
};

/// The one config both rows state: the operator's sharing consent, this
/// session's ceiling, and no memory extraction.
#[cfg(unix)]
fn config(ceiling_usd: &str) -> String {
    format!(
        "[ai]\nallow_data_sharing = true\n\n\
         [limits]\nsession_cost_usd = {ceiling_usd}\n\n\
         [memory]\nmode = 'off'\n"
    )
}

#[cfg(unix)]
fn listener() -> TcpListener {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    listener
}

#[cfg(unix)]
#[test]
fn the_limit_pauses_the_next_turn_and_a_raise_lets_it_go_on() {
    let release = Arc::new(AtomicBool::new(false));
    let mut server = spawn_script_server(
        listener(),
        vec![
            ScriptStep::NaturalWithCost {
                input_tokens: 1_000,
                cost_usd: 0.5,
            },
            ScriptStep::NaturalWithCost {
                input_tokens: 1_000,
                cost_usd: 0.25,
            },
        ],
        release,
    );
    let mut spawned =
        spawn_child_with_config_extra(&server.address, &config("0.5"), "cost-ceiling", &[]);
    spawned.send(b"first question\n");
    wait_for_stream(&spawned.stdout_buf, b"the-final-answer", "the first answer");
    // The panel states the one request, the reported cost, the ceiling and the
    // context share: the spend and the ceiling are the same figure here.
    spawned.send(b"/usage\n");
    wait_for_stream(
        &spawned.stdout_buf,
        "Session usage — 1 request".as_bytes(),
        "the usage panel",
    );
    wait_for_stream(&spawned.stdout_buf, b"Cost: $0.5", "the reported cost");
    wait_for_stream(
        &spawned.stdout_buf,
        "This chat: $0.50 of $0.50".as_bytes(),
        "the limit and what was spent",
    );
    wait_for_stream(&spawned.stdout_buf, b"Context: ", "the context share");
    // The next request would start at the limit, so the turn pauses instead.
    spawned.send(b"second question\n");
    wait_for_stream(
        &spawned.stderr_buf,
        b"The spending limit for this chat ($0.50) is reached",
        "the one-sentence stop",
    );
    let said = spawned.stderr_buf.lock().unwrap().clone();
    let said = String::from_utf8_lossy(&said);
    assert!(
        !said.contains("provider recovery"),
        "no provider failed: {said}"
    );
    assert_eq!(
        server.requests.load(Ordering::SeqCst),
        1,
        "the paused turn must not reach the provider"
    );
    spawned.send(b"/usage --limit 2\n");
    wait_for_stream(
        &spawned.stdout_buf,
        b"This chat: $0.50 of $2.00",
        "the raised limit",
    );
    let stdout = spawned.stdout_buf.lock().unwrap().clone();
    let stdout = String::from_utf8_lossy(&stdout);
    assert!(!stdout.contains("2 requests"), "one was sent: {stdout}");
    spawned.send(b"go on\n");
    wait_for_stream_count(
        &spawned.stdout_buf,
        b"the-final-answer",
        "answers",
        2,
        Duration::from_secs(30),
    );
    spawned.send(b"/exit\n");
    spawned.finish();
    server.join();
    assert_eq!(server.requests.load(Ordering::SeqCst), 2);
}

#[cfg(unix)]
#[test]
fn an_unreported_cost_never_stops_a_turn() {
    let release = Arc::new(AtomicBool::new(false));
    let mut server = spawn_script_server(
        listener(),
        vec![
            ScriptStep::NaturalWithUsage {
                input_tokens: 1_000,
            },
            ScriptStep::NaturalWithUsage {
                input_tokens: 2_000,
            },
        ],
        release,
    );
    let mut spawned =
        spawn_child_with_config_extra(&server.address, &config("0.01"), "cost-unreported", &[]);
    spawned.send(b"first question\n");
    wait_for_stream_count(
        &spawned.stdout_buf,
        b"the-final-answer",
        "answers",
        1,
        Duration::from_secs(30),
    );
    spawned.send(b"second question\n");
    wait_for_stream_count(
        &spawned.stdout_buf,
        b"the-final-answer",
        "answers",
        2,
        Duration::from_secs(30),
    );
    // The panel states the absence, and which model a limit cannot count.
    spawned.send(b"/usage\n");
    wait_for_stream(
        &spawned.stdout_buf,
        b"Cost: not reported by the provider",
        "the unreported cost",
    );
    wait_for_stream(
        &spawned.stdout_buf,
        b"not counting 2 calls whose cost is not known",
        "what the limit leaves out",
    );
    wait_for_stream(
        &spawned.stdout_buf,
        b"No known price: ",
        "the model without a price",
    );
    spawned.send(b"/exit\n");
    spawned.finish();
    server.join();
    assert_eq!(
        server.requests.load(Ordering::SeqCst),
        2,
        "an unreported cost must let both turns run"
    );
}
