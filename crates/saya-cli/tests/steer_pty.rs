#![cfg(not(windows))]

//! Real-terminal proof that Ctrl+T reaches a running turn: the real binary on a
//! real pty, a provider that holds its first answer, text typed and steered
//! while the turn runs, and the request the provider receives next.
//!
//! Every wait is a load ceiling, not a product bound.

use std::time::Duration;

#[path = "steer_pty/harness.rs"]
mod harness;
#[path = "steer_pty/provider.rs"]
mod provider;

use harness::Session;

const STEER: &str = "Also answer in French.";
const WAIT: Duration = Duration::from_secs(90);

/// Text typed while a turn runs is on screen, and the steer sent with Ctrl+T is
/// in the turn's next request, shown as `↳ steered`.
#[test]
fn a_steer_typed_during_a_turn_reaches_its_next_request() {
    let mut session = Session::open("steer", 0);
    session.wait_for("? help", WAIT);
    session.send_line("Read notes.txt and explain it.");
    session.provider().wait_for_requests(1, WAIT);

    session.send(STEER.as_bytes());
    session.wait_for(STEER, WAIT);
    session.send(b"\x14");
    session.provider().release();

    session.wait_for("↳ steered", WAIT);
    session.provider().wait_for_requests(2, WAIT);
    let bodies = session.provider().bodies();
    assert!(
        bodies.len() >= 2 && bodies[1].contains(STEER),
        "the turn's second request carries the steer: {bodies:?}"
    );
    assert!(
        !bodies[0].contains(STEER),
        "the first request predates the steer"
    );
}

/// After a tool round the steps are on screen; text typed then is still in the
/// composer, and the steer is in the request that follows.
#[test]
fn a_steer_typed_after_a_tool_round_is_visible_and_delivered() {
    let mut session = Session::open("round", 1);
    session.wait_for("? help", WAIT);
    session.send_line("Read notes.txt and explain it.");
    session.provider().wait_for_requests(2, WAIT);
    session.wait_for("Read notes.txt", WAIT);
    session.send(STEER.as_bytes());
    session.wait_for(STEER, WAIT);
    session.send(b"\x14");
    session.provider().release();
    session.wait_for("↳ steered", WAIT);
    session.provider().wait_for_requests(3, WAIT);
    let bodies = session.provider().bodies();
    assert!(
        bodies[2].contains(STEER),
        "the third request carries the steer"
    );
}

/// A steer typed while the turn's final answer is awaited joins the turn: the
/// answer is followed by one more request that carries it.
#[test]
fn a_steer_typed_during_the_final_answer_is_delivered_in_the_same_turn() {
    let mut session = Session::open("final", 2);
    session.wait_for("? help", WAIT);
    session.send_line("Read notes.txt and explain it.");
    session.provider().wait_for_requests(3, WAIT);
    session.send(STEER.as_bytes());
    session.wait_for(STEER, WAIT);
    session.send(b"\x14");
    session.provider().release();
    session.wait_for("↳ steered", WAIT);
    session.provider().wait_for_requests(4, WAIT);
    let bodies = session.provider().bodies();
    assert!(
        bodies[3].contains(STEER),
        "the fourth request carries the steer"
    );
}
