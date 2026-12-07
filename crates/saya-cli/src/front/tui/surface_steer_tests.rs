//! Steering through the surface's own path: the loop's Ctrl+T command is
//! performed on the session port, over a real run against a scripted provider,
//! while a tool call is in flight.

#![cfg(unix)]

use super::model::Model;
use super::msg::Cmd;
use super::run_cmd::perform;
use super::surface_fixture::surface_scripted;
use super::update::update;
use super::update_fixture::{ctrl_t, enter, steered, typed};
use crate::commands::coding::parent_turn_provider::Reply;
use crate::front::Entry;

const STEER: &str = "Also answer in French.";

/// A turn reads a file; the operator steers while the first request is out. The
/// second request of the same turn carries the steer, and the transcript shows
/// where it arrived.
#[tokio::test]
async fn a_steer_sent_while_a_turn_runs_is_in_its_next_request() {
    let fixture = surface_scripted(
        "steer",
        vec![
            Reply::Call {
                name: "read",
                arguments: serde_json::json!({"path": "missing.txt"}),
            },
            Reply::Text("done"),
        ],
    )
    .await;
    fixture.provider.hold_first();
    let mut model = Model::default();
    typed(&mut model, "read the file");
    for cmd in update(&mut model, enter()) {
        perform(fixture.port.as_ref(), cmd);
    }
    fixture.settle(1).await;
    typed(&mut model, STEER);
    let cmds = update(&mut model, ctrl_t());
    assert_eq!(cmds, vec![Cmd::Steer(STEER.to_owned())]);
    for cmd in cmds {
        perform(fixture.port.as_ref(), cmd);
    }
    fixture.provider.release();
    fixture.settle(2).await;

    let bodies = fixture.bodies();
    assert!(
        !bodies[0].contains(STEER),
        "the first request predates the steer"
    );
    assert!(
        bodies[1].contains(STEER),
        "the second request of the turn carries the steer: {}",
        bodies[1]
    );
    let counts = fixture.steered();
    assert_eq!(counts, vec![1], "the loop reported the delivery");
    for count in counts {
        update(&mut model, steered(count));
    }
    let shown = model.turns().iter().flat_map(|turn| turn.entries()).any(
        |entry| matches!(entry, Entry::Steered(notice) if notice.message == format!("↳ steered: {STEER}")),
    );
    assert!(shown, "the transcript shows the steer where it arrived");
}

/// The same, when the steer lands after the turn's first tool round: the next
/// request after it is the one that carries the steer.
#[tokio::test]
async fn a_steer_after_a_tool_round_is_in_the_following_request() {
    let read = || Reply::Call {
        name: "read",
        arguments: serde_json::json!({"path": "missing.txt"}),
    };
    let fixture = surface_scripted(
        "steer-late",
        vec![
            read(),
            Reply::Call {
                name: "read",
                arguments: serde_json::json!({"path": "other.txt"}),
            },
            Reply::Text("done"),
        ],
    )
    .await;
    fixture.provider.hold_request(1);
    let mut model = Model::default();
    typed(&mut model, "read the files");
    for cmd in update(&mut model, enter()) {
        perform(fixture.port.as_ref(), cmd);
    }
    fixture.settle(2).await;
    typed(&mut model, STEER);
    for cmd in update(&mut model, ctrl_t()) {
        perform(fixture.port.as_ref(), cmd);
    }
    fixture.provider.release();
    fixture.settle(3).await;
    let bodies = fixture.bodies();
    assert!(!bodies[1].contains(STEER));
    assert!(bodies[2].contains(STEER), "{}", bodies[2]);
    assert_eq!(fixture.steered(), vec![1]);
}
