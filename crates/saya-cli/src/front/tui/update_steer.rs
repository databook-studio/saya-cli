//! Steering a running turn: the composed text goes into the turn instead of
//! waiting behind it, and what the turn never delivered becomes the next turn.
//!
//! The model keeps every steered message until the loop says it arrived
//! (`AgentEvent::Steered`), so the ledger is exact: a message is delivered once
//! and shown where it arrived, or it is still here when the turn ends and is
//! sent as a turn of its own — never lost, never sent twice.

use saya_agent::{AgentEvent, MAX_STEERING_MESSAGE_BYTES};

use super::model::Model;
use super::model_turn::MAX_STEERS;
use super::msg::Cmd;
use super::update_submit::send;
use crate::front::{Entry, Notice};
use crate::slash::param_redact::redact_param_values;
use crate::slash::path_message::is_path_message;

/// What the surface says for a steer it cannot take.
const NOT_A_MESSAGE: &str = "Ctrl+T steers the model — run commands with Enter";
const TOO_LONG: &str = "steer too long — send it with Enter instead";

/// Ctrl+T while a turn runs: the composer's text, sent into the turn.
pub(super) fn steer(model: &mut Model, cmds: &mut Vec<Cmd>) {
    let text = model.composer().trim().to_owned();
    if text.is_empty() {
        return;
    }
    if text.starts_with('!') || (text.starts_with('/') && !is_path_message(&text)) {
        model.say(NOT_A_MESSAGE);
    } else if text.len() > MAX_STEERING_MESSAGE_BYTES {
        model.say(TOO_LONG);
    } else if !model.can_steer() {
        model.say(format!("{MAX_STEERS} steers are already waiting"));
    } else {
        model.take_composer();
        model.remember(&text);
        model.push_steer(text.clone());
        cmds.push(Cmd::Steer(text));
    }
}

/// The loop said `count` steering messages reached the model: each is shown in
/// the turn at the point it arrived.
pub(super) fn delivered(model: &mut Model, event: &AgentEvent) {
    if let AgentEvent::BackgroundDelivered { count } = event {
        // A finished helper's result reached the model. It is the loop's own
        // queue, so there is no ledger to settle: only the fact is shown.
        let noun = if *count == 1 { "result" } else { "results" };
        let message = format!("\u{21b3} sent {count} background helper {noun} to the model");
        model
            .transcript
            .current()
            .push(Entry::Notice(Notice { message }));
        return;
    }
    let AgentEvent::Steered { count } = event else {
        return;
    };
    for text in model.delivered_steers(*count) {
        let message = format!("↳ steered: {}", redact_param_values(&text));
        model
            .transcript
            .current()
            .push(Entry::Steered(Notice { message }));
    }
}

/// The turn ended: what it never delivered is the next turn, ahead of the line
/// queued behind it. Answers whether it sent one.
pub(super) fn undelivered(model: &mut Model, cmds: &mut Vec<Cmd>) -> bool {
    let left = model.take_steers();
    if left.is_empty() {
        return false;
    }
    send(model, left.join("\n\n"), cmds);
    true
}
