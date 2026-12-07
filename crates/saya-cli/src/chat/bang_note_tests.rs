//! What the next request carries about a `!` command: the command and its
//! bounded output, once, ahead of the user's message — and nothing when the
//! user never used `!`.

use serde_json::json;

use super::{MAX_NOTE_BYTES, MAX_PENDING, NOTE_LABEL, Notes};
use crate::chat::bang::{End, Ran};

fn ran(command: &str, stdout: &str) -> Ran {
    Ran::from_result(
        command,
        &json!({"exit_code": 0, "stdout": stdout, "stderr": ""}),
    )
}

#[test]
fn with_no_command_run_the_message_is_untouched() {
    let mut notes = Notes::default();
    assert_eq!(
        notes.attach("why did it fail?".to_owned()),
        "why did it fail?"
    );
}

#[test]
fn a_command_rides_the_next_message_once_and_in_a_labelled_untrusted_block() {
    let mut notes = Notes::default();
    notes.push(&ran("cargo test", "test result: FAILED. 1 failed"));
    let message = notes.attach("why did it fail?".to_owned());
    assert!(
        message.contains(NOTE_LABEL),
        "the block is labelled: {message}"
    );
    assert!(
        message.contains("$ cargo test") && message.contains("exit code: 0"),
        "{message}"
    );
    assert!(
        message.contains("test result: FAILED. 1 failed"),
        "{message}"
    );
    assert!(
        message.contains("you did not"),
        "the model is told the user ran it: {message}"
    );
    assert!(
        message.ends_with("\n\nwhy did it fail?"),
        "the user's words come last: {message}"
    );
    assert_eq!(
        notes.attach("and now?".to_owned()),
        "and now?",
        "a note rides one message"
    );
}

#[test]
fn a_refused_command_is_no_fact_the_model_needs() {
    let mut notes = Notes::default();
    notes.push(&Ran::refused(
        "rm x",
        "the command is denied by the permission rule `rm`",
    ));
    assert_eq!(notes.len(), 0);
    assert_eq!(notes.attach("hi".to_owned()), "hi");
}

#[test]
fn commands_come_in_the_order_they_ran_and_the_oldest_beyond_the_bound_is_dropped() {
    let mut notes = Notes::default();
    for n in 0..MAX_PENDING + 2 {
        notes.push(&ran(&format!("echo {n}"), &format!("out{n}")));
    }
    assert_eq!(notes.len(), MAX_PENDING);
    let message = notes.attach("go".to_owned());
    assert!(
        !message.contains("$ echo 0\n") && !message.contains("$ echo 1\n"),
        "{message}"
    );
    let first = message.find("$ echo 2\n").expect("the oldest kept note");
    let last = message
        .find(&format!("$ echo {}\n", MAX_PENDING + 1))
        .expect("the newest");
    assert!(first < last, "oldest first");
}

#[test]
fn one_note_never_outgrows_its_bound_even_for_an_enormous_output() {
    let mut notes = Notes::default();
    let mut big = ran("cat huge", "x");
    big.output = Some("y".repeat(200_000));
    big.command = "z".repeat(50_000);
    notes.push(&big);
    let message = notes.attach(String::new());
    assert!(
        message.len() <= MAX_NOTE_BYTES + 2,
        "{} bytes",
        message.len()
    );
}

#[test]
fn clearing_forgets_the_commands_of_a_conversation_that_is_gone() {
    let mut notes = Notes::default();
    notes.push(&ran("ls", "a"));
    notes.clear();
    assert_eq!(notes.attach("hi".to_owned()), "hi");
    let _ = End::TimedOut;
}
