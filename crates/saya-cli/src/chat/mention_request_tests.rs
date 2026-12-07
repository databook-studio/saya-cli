//! A file reference adds no byte to the request: the model reads a mentioned
//! file with its own read tool, so the message that goes out is the words that
//! were typed, whether or not the file exists or the path is refused.

#![cfg(unix)]

use std::fs;
use std::time::Duration;

use saya_agent::{ApprovalPolicy, NoopEventSink};

use super::compose::RunComposition;
use super::compose_fixture;
use super::operator_front_fixture;
use crate::commands::coding::parent_turn_provider::{Reply, Scripted};

/// Load ceiling, not a product bound: how long one scripted turn may take.
const RUN: Duration = Duration::from_secs(120);

/// A line a file holds that must never ride a request unless the model reads it.
const FILE_MARK: &str = "mention-file-content-marker-7f3a";

/// The turns' request bodies after running each message in one composed run.
async fn bodies_for(case: &str, messages: &[&str]) -> Vec<String> {
    let provider = Scripted::start_with_script(
        messages
            .iter()
            .map(|_| Reply::Text("ok"))
            .collect::<Vec<_>>(),
    );
    let fixture = compose_fixture::in_place(case, &provider.endpoint).await;
    let front = operator_front_fixture::non_interactive();
    let composed = fixture.into_parts(front.front(), case, ApprovalPolicy::Ask);
    let folder = composed.root.checkout_root();
    fs::create_dir(folder.join("src")).expect("the fixture directory creates");
    fs::write(folder.join("src/notes.txt"), FILE_MARK).expect("the fixture file writes");
    fs::write(folder.join(".env"), "TOKEN=mention-private-marker\n").expect("the fixture writes");
    let composition = RunComposition::compose(composed.application, composed.run)
        .await
        .expect("the session's run composes");
    composition.open().await.expect("the run opens");
    let job = composition.job().clone();
    for message in messages {
        let turn = tokio::time::timeout(RUN, job.run_next_turn(&NoopEventSink, message))
            .await
            .expect("the turn settles");
        assert!(turn.is_ok(), "the turn must run: {turn:?}");
    }
    provider.bodies()
}

/// Existing, missing and private references all send exactly the typed words.
#[tokio::test]
async fn a_file_reference_adds_no_bytes_to_the_request() {
    let messages = [
        "explain @src/notes.txt",
        "and what about @src/missing.rs",
        "and @.env",
    ];
    let bodies = bodies_for("mention-request", &messages).await;
    assert_eq!(bodies.len(), messages.len(), "one request per message");
    for (body, message) in bodies.iter().zip(messages) {
        assert!(body.contains(message), "{message} rides as typed");
        assert!(!body.contains(FILE_MARK), "no file content is inlined");
        assert!(!body.contains("mention-private-marker"), "{body}");
        assert!(!body.contains("mentioned files"), "no attachment block");
    }
}
