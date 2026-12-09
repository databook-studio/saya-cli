//! What a job's operator puts to the card for a file change: the target line
//! and the same bounded diff rows a session's own file tools show.

use super::super::CodingMessage;
use super::ChatOperator;
use crate::agent::tools::consent::{Answer, Operator};
use crate::commands::coding::JobSlot;
use saya_agent::{ApprovalChoice, CancellationToken};
use serde_json::json;
use std::sync::mpsc;

/// Asks the operator one call and returns the queued question's parts.
async fn asked(arguments: serde_json::Value) -> (String, Vec<String>) {
    let (sender, queue) = mpsc::sync_channel::<CodingMessage>(4);
    let operator = ChatOperator::new(sender, CancellationToken::new(), JobSlot::default());
    let answer = tokio::spawn(async move { operator.answer("job: write", &arguments).await });
    let message = loop {
        match queue.try_recv() {
            Ok(message) => break message,
            Err(mpsc::TryRecvError::Empty) => tokio::task::yield_now().await,
            Err(mpsc::TryRecvError::Disconnected) => panic!("the operator dropped its queue"),
        }
    };
    let CodingMessage::Question {
        target,
        change,
        respond,
        ..
    } = message
    else {
        panic!("a call is put as a question");
    };
    let _ = respond.send(ApprovalChoice::Deny);
    assert_eq!(answer.await.expect("answer"), Answer::Deny);
    (target, change)
}

#[tokio::test]
async fn a_write_question_carries_the_session_cards_diff_rows() {
    let arguments = json!({"path": "notes.md", "content": "one\ntwo\n"});
    let (target, change) = asked(arguments.clone()).await;
    assert_eq!(target, "path: notes.md");
    let expected = crate::change_diff::of(&arguments).expect("a write states a change");
    assert_eq!(change, expected.rows);
    assert!(
        change.iter().any(|row| row.starts_with("@@ -")),
        "{change:?}"
    );
    assert!(change.iter().any(|row| row == "+one"), "{change:?}");
}

#[tokio::test]
async fn an_edit_question_carries_its_hunk_and_a_shell_call_carries_none() {
    let edit = json!({"path": "a.py", "old_text": "x = 1", "new_text": "x = 2"});
    let (_, change) = asked(edit).await;
    assert!(change.iter().any(|row| row == "-x = 1"), "{change:?}");
    assert!(change.iter().any(|row| row == "+x = 2"), "{change:?}");

    let (_, change) = asked(json!({"command": "ls", "workdir": "."})).await;
    assert!(change.is_empty(), "{change:?}");
}
