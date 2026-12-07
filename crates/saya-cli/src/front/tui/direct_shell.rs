//! The block a `!` command leaves in the transcript.
//!
//! It is the step a model `shell` call draws — the same [`Step`], the same
//! renderer — so a command the operator ran reads like one the model ran:
//! the command, how it ended, and what it printed, bounded and redacted before
//! it got here.

use crate::chat::bang::{End, Ran};
use crate::front::view::{Activity, Step, StepState};

/// The one-step activity block for `ran`, already settled.
pub(super) fn block(ran: &Ran) -> Activity {
    let state = match &ran.end {
        End::Refused(reason) => StepState::Denied {
            reason: reason.clone(),
        },
        _ if ran.failed() => StepState::Failed {
            summary: ran.summary(),
        },
        _ => StepState::Done {
            summary: ran.summary(),
        },
    };
    let failed = matches!(state, StepState::Failed { .. });
    Activity {
        steps: vec![Step {
            tool: "shell".to_owned(),
            arguments: ran.arguments(),
            state,
            output: ran.output.clone(),
        }],
        ended: true,
        folded: false,
        failed,
    }
}

/// Runs `command` on the line's thread and delivers its block to the
/// transcript; its note waits on the line for the next message.
pub(super) async fn run(
    line: &mut crate::interactive::session::line_chat::Line,
    front: &super::run_front::Forward,
    command: &str,
) {
    let ran = line.bang(command).await;
    front.deliver(super::msg::Worker {
        direct: Some(super::direct::DirectOutcome::Shell(ran)),
        ..super::msg::Worker::default()
    });
}
