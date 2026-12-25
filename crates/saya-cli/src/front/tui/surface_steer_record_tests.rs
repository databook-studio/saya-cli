//! A turn steered during its final answer, through the surface's own path: the
//! saved record keeps both answers apart and the steer between them, and the
//! export reads it back.

#![cfg(unix)]

use std::time::{Duration, Instant};

use super::run_cmd::CmdPort;
use super::surface_fixture::surface_scripted;
use crate::commands::coding::parent_turn_provider::Reply;
use crate::commands::saved_sessions::export::{ExportRequest, export_record};

const STEER: &str = "Also answer in French.";

#[tokio::test]
async fn a_steered_final_answer_is_saved_and_exported_as_two_answers_and_the_steer() {
    let fixture = surface_scripted(
        "steer-record",
        vec![Reply::Text("It passes."), Reply::Text("Il passe.")],
    )
    .await;
    fixture.provider.hold_first();
    fixture.port.send("does the test pass?".to_owned());
    fixture.settle(1).await;
    fixture.port.steer(STEER.to_owned());
    fixture.provider.release();
    fixture.settle(2).await;
    let deadline = Instant::now() + Duration::from_secs(20);
    while fixture.line.busy() || fixture.line.queued() || fixture.state().turns.is_empty() {
        assert!(Instant::now() < deadline, "the line never settled the turn");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }

    let record = fixture.state().redacted();
    assert_eq!(record.turns.len(), 1, "the steer continued the turn");
    let turn = &record.turns[0];
    assert_eq!(turn.assistant, "It passes.\n\nIl passe.");
    assert_eq!(turn.steers.len(), 1, "the record keeps the steer");
    assert_eq!(turn.steers[0].text, STEER);
    assert_eq!(turn.steers[0].after, "It passes.".len());

    let path = fixture.folder.join("steered-export.md");
    let request = ExportRequest {
        path: Some(path.as_path()),
        overwrite: true,
    };
    export_record(&record, &fixture.folder, &request).expect("the export is written");
    let text = std::fs::read_to_string(&path).expect("the export is readable");
    assert!(
        text.contains(&format!("It passes.\n\n> ↳ steered: {STEER}\n\nIl passe.")),
        "{text}"
    );
}

#[test]
fn a_steer_that_mentions_a_file_says_it_was_not_attached() {
    let (msgs, mut queue) = tokio::sync::mpsc::unbounded_channel();
    let front = super::run_front::Forward::new(msgs);
    front.note_steer("also read @notes.txt");
    let said = format!(
        "{:?}",
        queue.try_recv().map(|msg| match msg {
            super::msg::Msg::Chat(crate::chat::ChatEvent::Notice { message }) => message,
            _ => String::new(),
        })
    );
    assert!(said.contains("not attached: @notes.txt"), "{said}");
    front.note_steer("plain words");
    assert!(queue.try_recv().is_err(), "nothing to say");
}
