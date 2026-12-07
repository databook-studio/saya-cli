//! The block a `!` command leaves in the transcript is a model `shell` step:
//! the same renderer draws the command, how it ended, and what it printed.

use crate::chat::bang::{End, Ran};
use crate::front::tui::direct_shell::block;
use crate::front::view::{Entry, TurnView, UserMessage};

use super::transcript_steps_fixture::{facts, rows_in};

fn turn_of(ran: &Ran) -> TurnView {
    let mut turn = TurnView::default();
    turn.push(Entry::UserMessage(UserMessage {
        text: format!("!{}", ran.command),
    }));
    turn.push(Entry::Activity(block(ran)));
    turn
}

#[test]
fn a_command_that_exited_zero_reads_as_a_finished_step_with_its_output() {
    let ran = Ran {
        command: "git status".to_owned(),
        end: End::Exited(0),
        output: Some("On branch main\nnothing to commit, working tree clean".to_owned()),
    };
    insta::assert_snapshot!(rows_in(&turn_of(&ran), &facts(true), 100, 40).join("\n"));
}

#[test]
fn a_failing_command_reads_as_a_failed_step_and_keeps_its_output() {
    let ran = Ran {
        command: "cargo test".to_owned(),
        end: End::Exited(101),
        output: Some("test pricing::total ... FAILED\n1 failed; 2 passed".to_owned()),
    };
    insta::assert_snapshot!(rows_in(&turn_of(&ran), &facts(true), 100, 40).join("\n"));
}

#[test]
fn a_refused_command_reads_as_a_denied_step_in_the_policy_s_words() {
    let ran = Ran::refused(
        "rm -rf build",
        "the command is denied by the permission rule `rm`",
    );
    let rows = rows_in(&turn_of(&ran), &facts(true), 100, 40).join("\n");
    assert!(
        rows.contains("denied by the permission rule `rm`"),
        "{rows}"
    );
}
