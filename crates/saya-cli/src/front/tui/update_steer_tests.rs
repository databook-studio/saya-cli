//! Steering a running turn (Ctrl+T): the text goes into the turn and is shown
//! where it arrived; Enter keeps queueing; a turn that ends first sends it as
//! the next turn, once, ahead of the queued line.

use super::model::Model;
use super::msg::{Cmd, Msg};
use super::update::update;
use super::update_fixture::{ctrl_t, enter, steered, turn_ended, typed};
use crate::chat::ChatEvent;
use crate::front::Entry;

/// A model with a turn running.
fn running() -> Model {
    let mut model = Model::default();
    typed(&mut model, "first");
    assert_eq!(update(&mut model, enter()).len(), 1);
    model
}

fn notices(model: &Model) -> Vec<String> {
    model
        .turns()
        .iter()
        .flat_map(|turn| turn.entries())
        .filter_map(|entry| match entry {
            Entry::Notice(notice) | Entry::Steered(notice) => Some(notice.message.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn ctrl_t_steers_the_composed_text_into_the_running_turn() {
    let mut model = running();
    typed(&mut model, "use the orders table");
    let cmds = update(&mut model, ctrl_t());
    assert_eq!(cmds, vec![Cmd::Steer("use the orders table".to_owned())]);
    assert_eq!(model.composer(), "");
    assert_eq!(model.queued(), None, "a steer is not a queued line");
    assert_eq!(model.steered, vec!["use the orders table".to_owned()]);
}

/// A background helper's result that rode a request is said once, in the turn
/// it reached, and never touches the steers waiting to be delivered.
#[test]
fn delivered_background_results_are_noted_in_the_turn() {
    let mut model = running();
    typed(&mut model, "use the orders table");
    update(&mut model, ctrl_t());
    update(
        &mut model,
        Msg::Chat(ChatEvent::Agent(
            saya_agent::AgentEvent::BackgroundDelivered { count: 2 },
        )),
    );
    assert_eq!(
        notices(&model),
        vec!["\u{21b3} sent 2 background helper results to the model".to_owned()]
    );
    assert_eq!(model.steered, vec!["use the orders table".to_owned()]);
    update(
        &mut model,
        Msg::Chat(ChatEvent::Agent(
            saya_agent::AgentEvent::BackgroundDelivered { count: 1 },
        )),
    );
    assert_eq!(
        notices(&model).last().unwrap(),
        "\u{21b3} sent 1 background helper result to the model"
    );
}

#[test]
fn ctrl_t_with_no_turn_running_does_nothing() {
    let mut model = Model::default();
    typed(&mut model, "hello");
    assert!(update(&mut model, ctrl_t()).is_empty());
    assert_eq!(model.composer(), "hello");
    assert!(model.steered.is_empty());
}

#[test]
fn enter_still_queues_while_a_steer_waits() {
    let mut model = running();
    typed(&mut model, "steer me");
    update(&mut model, ctrl_t());
    typed(&mut model, "later");
    assert!(update(&mut model, enter()).is_empty());
    assert_eq!(model.queued(), Some("later"));
}

#[test]
fn a_delivered_steer_is_shown_where_it_arrived_and_not_sent_again() {
    let mut model = running();
    typed(&mut model, "use the orders table");
    update(&mut model, ctrl_t());
    assert!(update(&mut model, steered(1)).is_empty());
    assert!(model.steered.is_empty());
    assert_eq!(notices(&model), vec!["↳ steered: use the orders table"]);
    let after = update(&mut model, turn_ended());
    assert!(
        after.is_empty(),
        "a delivered steer is never sent again: {after:?}"
    );
}

#[test]
fn a_steer_the_turn_never_delivered_is_the_next_turn() {
    let mut model = running();
    typed(&mut model, "one more thing");
    update(&mut model, ctrl_t());
    let cmds = update(&mut model, turn_ended());
    assert_eq!(cmds, vec![Cmd::Send("one more thing".to_owned())]);
    assert!(model.steered.is_empty());
    assert!(model.is_busy());
}

#[test]
fn undelivered_steers_go_first_then_the_queued_line() {
    let mut model = running();
    typed(&mut model, "a");
    update(&mut model, ctrl_t());
    typed(&mut model, "b");
    update(&mut model, ctrl_t());
    typed(&mut model, "queued");
    update(&mut model, enter());
    let first = update(&mut model, turn_ended());
    assert_eq!(first, vec![Cmd::Send("a\n\nb".to_owned())]);
    assert_eq!(model.queued(), Some("queued"));
    let second = update(&mut model, turn_ended());
    assert_eq!(second, vec![Cmd::Send("queued".to_owned())]);
}

#[test]
fn only_four_steers_may_wait() {
    let mut model = running();
    for word in ["a", "b", "c", "d"] {
        typed(&mut model, word);
        assert_eq!(update(&mut model, ctrl_t()).len(), 1);
    }
    typed(&mut model, "e");
    assert!(update(&mut model, ctrl_t()).is_empty());
    assert_eq!(
        model.composer(),
        "e",
        "a refused steer stays in the composer"
    );
    assert_eq!(model.steered.len(), 4);
}

#[test]
fn a_command_line_or_an_oversize_text_is_not_steered() {
    let mut model = running();
    model.insert("/status");
    assert!(update(&mut model, ctrl_t()).is_empty());
    assert_eq!(model.composer(), "/status");
    let _ = model.take_composer();
    model.insert(&"x".repeat(saya_agent::MAX_STEERING_MESSAGE_BYTES + 1));
    assert!(update(&mut model, ctrl_t()).is_empty());
    assert!(model.steered.is_empty());
}
